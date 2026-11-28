//! Construção do Router e middlewares.

use std::sync::Arc;

use axum::{
    extract::{DefaultBodyLimit, FromRef, Request},
    http::{header, HeaderValue},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use axum_extra::extract::cookie::Key;
use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::error::AppError;
use crate::repository::Repositorio;
use crate::routes;

/// Conteúdo do CSS servido em `/static/estilo.css`.
const ESTILO_CSS: &str = include_str!("../templates/estilo.css");

/// Tamanho máximo do corpo das requisições (64 KiB).
pub const LIMITE_CORPO_BYTES: usize = 64 * 1024;

/// Política de segurança de conteúdo: somente recursos da própria origem, sem script inline.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self'; \
object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

/// Estado compartilhado da aplicação.
#[derive(Clone)]
pub struct AppState {
    pub repo: Arc<dyn Repositorio>,
    pub config: Config,
    /// Chave de assinatura dos cookies, derivada de `config.jwt_secret`.
    pub key: Key,
    /// Limitador de tentativas de login (compartilhado entre clones).
    pub limitador_login: crate::ratelimit::LimitadorLogin,
}

impl AppState {
    pub fn new(repo: Arc<dyn Repositorio>, config: Config) -> Self {
        let key = derivar_chave_cookie(&config.jwt_secret);
        Self {
            repo,
            config,
            key,
            limitador_login: crate::ratelimit::LimitadorLogin::new(),
        }
    }
}

/// Deriva de forma determinística os 64 bytes exigidos por `Key` a partir do
/// segredo, sem depender do tamanho dele.
fn derivar_chave_cookie(segredo: &str) -> Key {
    let mut bytes = Vec::with_capacity(64);
    for rotulo in [
        "rustyield:cookie:assinatura:",
        "rustyield:cookie:criptografia:",
    ] {
        let mut h = Sha256::new();
        h.update(rotulo.as_bytes());
        h.update(segredo.as_bytes());
        bytes.extend_from_slice(&h.finalize());
    }
    Key::from(&bytes)
}

impl FromRef<AppState> for Key {
    fn from_ref(state: &AppState) -> Key {
        state.key.clone()
    }
}

impl FromRef<AppState> for Config {
    fn from_ref(state: &AppState) -> Config {
        state.config.clone()
    }
}

impl FromRef<AppState> for Arc<dyn Repositorio> {
    fn from_ref(state: &AppState) -> Arc<dyn Repositorio> {
        state.repo.clone()
    }
}

async fn estilo() -> Response {
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/css; charset=utf-8"),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=3600"),
            ),
        ],
        ESTILO_CSS,
    )
        .into_response()
}

/// Liveness: não consulta o banco.
async fn health() -> &'static str {
    "ok"
}

/// Acrescenta os cabeçalhos de segurança a toda resposta.
async fn cabecalhos_seguranca(req: Request, next: Next) -> Response {
    let mut resposta = next.run(req).await;
    let h = resposta.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    resposta
}

/// Camadas transversais: limite de corpo e cabeçalhos de segurança.
fn aplicar_camadas<S>(router: Router<S>) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router
        .layer(DefaultBodyLimit::max(LIMITE_CORPO_BYTES))
        .layer(middleware::from_fn(cabecalhos_seguranca))
}

async fn nao_encontrado() -> AppError {
    AppError::NaoEncontrado("Página não encontrada")
}

/// Monta o roteador completo da aplicação.
pub fn criar_router(state: AppState) -> Router {
    let router = Router::new()
        .route("/health", get(health))
        .route("/static/estilo.css", get(estilo))
        .merge(routes::auth::router())
        .merge(routes::ativos::router())
        .merge(routes::valor_atual::router())
        .merge(routes::dashboard::router())
        .merge(routes::exportar::router())
        .fallback(nao_encontrado)
        .with_state(state);
    aplicar_camadas(router)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{to_bytes, Body},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    #[test]
    fn chave_e_deterministica_para_segredo_curto() {
        let a = derivar_chave_cookie("x");
        let b = derivar_chave_cookie("x");
        assert_eq!(a.signing(), b.signing());
        assert_ne!(a.signing(), derivar_chave_cookie("y").signing());
    }

    #[tokio::test]
    async fn base_do_layout_compila_e_erro_404_tem_link_inicial() {
        let r = AppError::NaoEncontrado("Página não encontrada").into_response();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        let b = to_bytes(r.into_body(), usize::MAX).await.unwrap();
        let t = String::from_utf8(b.to_vec()).unwrap();
        assert!(t.contains("/static/estilo.css"));
        assert!(t.contains("href=\"/\""));
    }

    #[tokio::test]
    async fn estilo_e_servido_como_css() {
        let app: Router = Router::new().route("/static/estilo.css", get(estilo));
        let r = app
            .oneshot(
                Request::builder()
                    .uri("/static/estilo.css")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert!(r
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("text/css"));
    }

    fn router_teste() -> Router {
        aplicar_camadas(
            Router::new()
                .route("/health", get(health))
                .route("/eco", axum::routing::post(|axum::Form(_): axum::Form<std::collections::HashMap<String, String>>| async { "ok" }))
                .fallback(nao_encontrado),
        )
    }

    #[tokio::test]
    async fn health_responde_ok_com_cabecalhos_de_seguranca() {
        let r = router_teste()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let h = r.headers().clone();
        assert_eq!(h[header::X_FRAME_OPTIONS], "DENY");
        assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(h[header::REFERRER_POLICY], "same-origin");
        let csp = h[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .to_string();
        assert!(csp.contains("default-src 'self'"));
        assert!(csp.contains("script-src 'self'"));
        assert!(!csp.contains("unsafe-inline"));
        let b = to_bytes(r.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&b[..], b"ok");
    }

    #[tokio::test]
    async fn cabecalhos_tambem_valem_para_404() {
        let r = router_teste()
            .oneshot(Request::builder().uri("/nada").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        assert_eq!(r.headers()[header::X_FRAME_OPTIONS], "DENY");
    }

    fn post_com_corpo(tam: usize) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri("/eco")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(format!("a={}", "x".repeat(tam))))
            .unwrap()
    }

    #[tokio::test]
    async fn corpo_acima_do_limite_retorna_413() {
        let r = router_teste()
            .oneshot(post_com_corpo(LIMITE_CORPO_BYTES + 1))
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(r.headers()[header::X_FRAME_OPTIONS], "DENY");
    }

    #[tokio::test]
    async fn corpo_dentro_do_limite_e_aceito() {
        let r = router_teste().oneshot(post_com_corpo(1024)).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
    }
}
