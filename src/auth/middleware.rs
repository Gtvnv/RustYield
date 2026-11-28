//! Extractor/middleware de sessão (Usuario autenticado | Visitante) e token CSRF.
//!
//! O extractor é desacoplado do `AppState`: exige apenas que o estado do
//! roteador permita extrair `Key` (chave de assinatura dos cookies) e `Config`
//! (segredo do JWT) via `FromRef`.

use std::convert::Infallible;

use axum::{
    extract::{FromRef, FromRequestParts},
    http::request::Parts,
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::extract::cookie::{Cookie, Key, SignedCookieJar};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use uuid::Uuid;

use super::{verificar_jwt, Claims, JWT_VALIDADE_SEGUNDOS};
use crate::config::Config;
use crate::error::AppError;

/// Nome do cookie de sessão.
pub const COOKIE_SESSAO: &str = "sessao";

/// Rota para a qual visitantes são redirecionados.
pub const ROTA_LOGIN: &str = "/login";

type HmacSha256 = Hmac<Sha256>;

/// Usuário autenticado extraído do cookie de sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessaoUsuario {
    pub id: Uuid,
    pub claims: Claims,
    /// JWT original (usado para derivar o token CSRF).
    pub jwt: String,
}

/// Resultado da leitura da sessão. Não distingue token ausente, expirado,
/// malformado ou com assinatura inválida (Requirement 3.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sessao {
    Usuario(SessaoUsuario),
    Visitante,
}

impl<S> FromRequestParts<S> for Sessao
where
    S: Send + Sync,
    Key: FromRef<S>,
    Config: FromRef<S>,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let jar = match SignedCookieJar::<Key>::from_request_parts(parts, state).await {
            Ok(j) => j,
            Err(e) => match e {},
        };
        let config = Config::from_ref(state);
        let sessao = jar
            .get(COOKIE_SESSAO)
            .and_then(|c| {
                let jwt = c.value().to_string();
                verificar_jwt(&jwt, &config.jwt_secret)
                    .ok()
                    .map(|claims| (jwt, claims))
            })
            .map(|(jwt, claims)| {
                Sessao::Usuario(SessaoUsuario {
                    id: claims.sub,
                    claims,
                    jwt,
                })
            })
            .unwrap_or(Sessao::Visitante);
        Ok(sessao)
    }
}

/// Extractor para rotas protegidas: redireciona o visitante para `/login`
/// sem executar o handler (nenhum conteúdo protegido é revelado).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsuarioAutenticado(pub SessaoUsuario);

impl<S> FromRequestParts<S> for UsuarioAutenticado
where
    S: Send + Sync,
    Key: FromRef<S>,
    Config: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Sessao::from_request_parts(parts, state).await {
            Ok(Sessao::Usuario(u)) => Ok(UsuarioAutenticado(u)),
            Ok(Sessao::Visitante) => Err(Redirect::to(ROTA_LOGIN).into_response()),
            Err(e) => match e {},
        }
    }
}

/// Cria o cookie de sessão: HttpOnly, SameSite=Lax, Secure opcional e expiração igual à do JWT.
/// Adicione-o a um `SignedCookieJar` para que seja assinado.
pub fn criar_cookie_sessao(jwt: &str, secure: bool) -> Cookie<'static> {
    let secure = if secure { "; Secure" } else { "" };
    let texto = format!(
        "{COOKIE_SESSAO}={jwt}; HttpOnly; SameSite=Lax; Path=/; Max-Age={JWT_VALIDADE_SEGUNDOS}{secure}"
    );
    Cookie::parse(texto).expect("cookie de sessão bem formado")
}

/// Cookie usado para remover a sessão (logout).
pub fn remover_cookie_sessao() -> Cookie<'static> {
    let mut c = Cookie::from(COOKIE_SESSAO);
    c.set_path("/");
    c
}

fn mac_csrf(claims: &Claims, segredo: &str) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(segredo.as_bytes())
        .expect("HMAC aceita chave de qualquer tamanho");
    mac.update(format!("{}:{}", claims.sub, claims.iat).as_bytes());
    mac
}

fn para_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn comparar_tempo_constante(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Gera o token CSRF: HMAC-SHA256 (hex) sobre `sub` e `iat` do JWT.
pub fn gerar_token_csrf(jwt: &str, segredo: &str) -> Result<String, AppError> {
    let claims = verificar_jwt(jwt, segredo).map_err(|_| {
        tracing::warn!("falha ao gerar token CSRF: JWT inválido");
        AppError::NaoAutorizado
    })?;
    Ok(para_hex(
        &mac_csrf(&claims, segredo).finalize().into_bytes(),
    ))
}

/// Valida o token CSRF recebido comparando em tempo constante.
pub fn validar_token_csrf(jwt: &str, segredo: &str, token: &str) -> Result<(), AppError> {
    let esperado = gerar_token_csrf(jwt, segredo)?;
    if comparar_tempo_constante(esperado.as_bytes(), token.as_bytes()) {
        Ok(())
    } else {
        tracing::warn!("token CSRF ausente ou inválido");
        Err(AppError::NaoAutorizado)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::emitir_jwt;
    use axum::{
        body::Body,
        http::{header, Request, StatusCode},
        routing::get,
        Router,
    };
    use tower::ServiceExt;

    const SEGREDO: &str = "segredo-de-teste-com-tamanho-suficiente";

    #[derive(Clone)]
    struct Estado {
        key: Key,
        config: Config,
    }
    impl FromRef<Estado> for Key {
        fn from_ref(s: &Estado) -> Key {
            s.key.clone()
        }
    }
    impl FromRef<Estado> for Config {
        fn from_ref(s: &Estado) -> Config {
            s.config.clone()
        }
    }

    fn estado() -> Estado {
        Estado {
            key: Key::generate(),
            config: Config {
                database_url: "x".into(),
                jwt_secret: SEGREDO.into(),
                port: 80,
                cookie_secure: false,
            },
        }
    }

    fn app(e: Estado) -> Router {
        Router::new()
            .route(
                "/privado",
                get(|u: UsuarioAutenticado| async move { u.0.id.to_string() }),
            )
            .route(
                "/sessao",
                get(|s: Sessao| async move {
                    match s {
                        Sessao::Usuario(_) => "usuario",
                        Sessao::Visitante => "visitante",
                    }
                }),
            )
            .with_state(e)
    }

    /// Valor `nome=valor` do cookie assinado para enviar no header Cookie.
    fn cookie_assinado(key: &Key, jwt: &str) -> String {
        let jar = SignedCookieJar::new(key.clone()).add(criar_cookie_sessao(jwt, false));
        let resp = jar.into_response();
        let sc = resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        sc.split(';').next().unwrap().to_string()
    }

    async fn chamar(e: Estado, rota: &str, cookie: Option<String>) -> Response {
        let mut req = Request::builder().uri(rota);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        app(e)
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    async fn corpo(r: Response) -> String {
        let b = axum::body::to_bytes(r.into_body(), usize::MAX)
            .await
            .unwrap();
        String::from_utf8(b.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn cookie_valido_autentica() {
        let e = estado();
        let id = Uuid::new_v4();
        let jwt = emitir_jwt(id, SEGREDO).unwrap();
        let c = cookie_assinado(&e.key, &jwt);
        let r = chamar(e, "/privado", Some(c)).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(corpo(r).await, id.to_string());
    }

    #[tokio::test]
    async fn ausente_malformado_nao_assinado_e_jwt_invalido_viram_visitante() {
        let e = estado();
        let jwt_outro =
            emitir_jwt(Uuid::new_v4(), "outro-segredo-completamente-diferente").unwrap();
        let casos = [
            None,
            Some("sessao=lixo".to_string()),
            // JWT válido, porém sem assinatura de cookie
            Some(format!(
                "{COOKIE_SESSAO}={}",
                emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap()
            )),
            // cookie assinado com JWT de outro segredo
            Some(cookie_assinado(&e.key, &jwt_outro)),
            Some(cookie_assinado(&e.key, "a.b.c")),
        ];
        for c in casos {
            let r = chamar(e.clone(), "/sessao", c.clone()).await;
            assert_eq!(corpo(r).await, "visitante", "{c:?}");
            let r = chamar(e.clone(), "/privado", c).await;
            assert_eq!(r.status(), StatusCode::SEE_OTHER);
            assert_eq!(r.headers().get(header::LOCATION).unwrap(), ROTA_LOGIN);
        }
    }

    #[test]
    fn cookie_de_sessao_tem_atributos_de_seguranca() {
        let c = criar_cookie_sessao("tok", false);
        assert_eq!(c.secure(), None);
        assert_eq!(criar_cookie_sessao("tok", true).secure(), Some(true));
        assert_eq!(c.http_only(), Some(true));
        assert_eq!(
            c.same_site(),
            Some(axum_extra::extract::cookie::SameSite::Lax)
        );
        assert_eq!(c.max_age().map(|d| d.whole_seconds()), Some(86_400));
        assert_eq!(remover_cookie_sessao().name(), COOKIE_SESSAO);
    }

    #[test]
    fn csrf_gera_hex_deterministico_e_valida() {
        let jwt = emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap();
        let t = gerar_token_csrf(&jwt, SEGREDO).unwrap();
        assert_eq!(t.len(), 64);
        assert!(t.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(t, gerar_token_csrf(&jwt, SEGREDO).unwrap());
        assert!(validar_token_csrf(&jwt, SEGREDO, &t).is_ok());
    }

    #[test]
    fn csrf_rejeita_vazio_alterado_e_de_outro_usuario() {
        let jwt = emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap();
        let outro = emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap();
        let t = gerar_token_csrf(&jwt, SEGREDO).unwrap();
        let t_outro = gerar_token_csrf(&outro, SEGREDO).unwrap();
        let mut alterado = t.clone();
        alterado.pop();
        for ruim in ["", "abc", alterado.as_str(), t_outro.as_str()] {
            assert!(matches!(
                validar_token_csrf(&jwt, SEGREDO, ruim),
                Err(AppError::NaoAutorizado)
            ));
        }
        assert!(matches!(
            validar_token_csrf("invalido", SEGREDO, &t),
            Err(AppError::NaoAutorizado)
        ));
    }
}
