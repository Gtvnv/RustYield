//! Cadastro, login e logout.

use std::sync::OnceLock;

use askama::Template;
use axum::{
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Form, Router,
};
use axum_extra::extract::cookie::SignedCookieJar;

use crate::app::AppState;
use crate::auth::middleware::{criar_cookie_sessao, remover_cookie_sessao, Sessao, ROTA_LOGIN};
use crate::auth::{emitir_jwt, hash_senha, verificar_senha};
use crate::error::{AppError, ErrosValidacao};
use crate::models::{LoginInput, NovoUsuario, NovoUsuarioInput};
use crate::ratelimit::LimitadorLogin;
use crate::repository::RepoError;
use crate::validation::usuario::{
    validar_cadastro_usuario, validar_login, MENSAGEM_LOGIN_INVALIDO,
};

/// Mensagem exibida quando o nome de usuário já existe.
pub const MENSAGEM_NOME_EM_USO: &str = "Nome de usuário já está em uso";
/// Mensagem exibida quando o cadastro falha por erro interno.
pub const MENSAGEM_CADASTRO_FALHOU: &str =
    "Não foi possível concluir o cadastro no momento. Tente novamente em instantes.";
/// Mensagem exibida quando o login falha por erro interno.
pub const MENSAGEM_LOGIN_FALHOU: &str =
    "Não foi possível entrar no momento. Tente novamente em instantes.";
/// Mensagem do bloqueio por excesso de tentativas (não revela se o usuário existe).
pub const MENSAGEM_LOGIN_BLOQUEADO: &str =
    "Muitas tentativas de login. Aguarde alguns minutos e tente novamente.";
/// Mensagem quando a confirmação de senha difere da senha.
pub const MENSAGEM_SENHAS_DIFERENTES: &str = "A confirmação da senha deve ser igual à senha";

#[derive(Template)]
#[template(path = "cadastro.html")]
struct CadastroTemplate {
    nome_usuario: String,
    erro_geral: Option<String>,
    erro_nome_usuario: Option<String>,
    erro_senha: Option<String>,
    erro_confirmacao: Option<String>,
}

#[derive(Template)]
#[template(path = "login.html")]
struct LoginTemplate {
    nome_usuario: String,
    erro_geral: Option<String>,
}

fn renderizar<T: Template>(status: StatusCode, t: T) -> Response {
    match t.render() {
        Ok(html) => (status, Html(html)).into_response(),
        Err(e) => AppError::Interno(format!("falha ao renderizar template: {e}")).into_response(),
    }
}

/// Rotas de autenticação.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/cadastro", get(cadastro_form).post(cadastro_enviar))
        .route("/login", get(login_form).post(login_enviar))
        .route("/logout", post(logout))
}

fn pagina_cadastro(
    status: StatusCode,
    nome: String,
    erros: &ErrosValidacao,
    geral: Option<&str>,
) -> Response {
    renderizar(
        status,
        CadastroTemplate {
            nome_usuario: nome,
            erro_geral: geral.map(str::to_owned),
            erro_nome_usuario: erros.mensagem_do_campo("nome_usuario").map(str::to_owned),
            erro_senha: erros.mensagem_do_campo("senha").map(str::to_owned),
            erro_confirmacao: erros
                .mensagem_do_campo("confirmacao_senha")
                .map(str::to_owned),
        },
    )
}

fn pagina_login(status: StatusCode, nome: String, erro: Option<&str>) -> Response {
    renderizar(
        status,
        LoginTemplate {
            nome_usuario: nome,
            erro_geral: erro.map(str::to_owned),
        },
    )
}

async fn cadastro_form() -> Response {
    pagina_cadastro(StatusCode::OK, String::new(), &ErrosValidacao::novo(), None)
}

async fn cadastro_enviar(
    State(estado): State<AppState>,
    Form(input): Form<NovoUsuarioInput>,
) -> Response {
    let mut erros = validar_cadastro_usuario(&input).err().unwrap_or_default();
    if input.senha != input.confirmacao_senha {
        erros.adicionar("confirmacao_senha", MENSAGEM_SENHAS_DIFERENTES);
    }
    if !erros.is_empty() {
        return pagina_cadastro(StatusCode::OK, input.nome_usuario, &erros, None);
    }

    let senha_hash = hash_senha(&input.senha);
    let novo = NovoUsuario {
        nome_usuario: input.nome_usuario.clone(),
        senha_hash,
    };
    match estado.repo.criar_usuario(novo).await {
        Ok(_) => Redirect::to(ROTA_LOGIN).into_response(),
        Err(RepoError::NomeUsuarioDuplicado) => {
            let mut e = ErrosValidacao::novo();
            e.adicionar("nome_usuario", MENSAGEM_NOME_EM_USO);
            pagina_cadastro(StatusCode::OK, input.nome_usuario, &e, None)
        }
        Err(e) => {
            tracing::error!(detalhe = %e, "falha ao criar usuário");
            pagina_cadastro(
                StatusCode::INTERNAL_SERVER_ERROR,
                input.nome_usuario,
                &ErrosValidacao::novo(),
                Some(MENSAGEM_CADASTRO_FALHOU),
            )
        }
    }
}

async fn login_form(sessao: Sessao) -> Response {
    match sessao {
        Sessao::Usuario(_) => Redirect::to("/").into_response(),
        Sessao::Visitante => pagina_login(StatusCode::OK, String::new(), None),
    }
}

/// Hash fictício verificado quando o usuário não existe, para que o tempo de
/// resposta não revele a existência do nome de usuário.
fn hash_ficticio() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| hash_senha("senha-ficticia-para-igualar-tempo"))
}

/// Registra a falha no limitador (por nome de usuário normalizado) e devolve
/// a resposta padrão de credenciais inválidas. Nomes vazios não são contados.
fn falha_de_login(estado: &AppState, nome: String) -> Response {
    if !nome.trim().is_empty() && estado.limitador_login.registrar_falha(&nome) {
        tracing::warn!(
            usuario = %LimitadorLogin::normalizar(&nome).chars().take(64).collect::<String>(),
            "limite de falhas de login atingido; usuário bloqueado temporariamente"
        );
    }
    pagina_login(StatusCode::OK, nome, Some(MENSAGEM_LOGIN_INVALIDO))
}

async fn login_enviar(
    State(estado): State<AppState>,
    jar: SignedCookieJar,
    Form(input): Form<LoginInput>,
) -> Response {
    // Bloqueio antes de qualquer consulta: a resposta é a mesma exista ou não o usuário.
    if estado.limitador_login.bloqueado(&input.nome_usuario) {
        tracing::warn!(
            usuario = %LimitadorLogin::normalizar(&input.nome_usuario).chars().take(64).collect::<String>(),
            "tentativa de login bloqueada pelo limitador"
        );
        return pagina_login(
            StatusCode::TOO_MANY_REQUESTS,
            input.nome_usuario,
            Some(MENSAGEM_LOGIN_BLOQUEADO),
        );
    }

    if validar_login(&input).is_err() {
        return falha_de_login(&estado, input.nome_usuario);
    }

    let usuario = match estado
        .repo
        .buscar_usuario_por_nome(&input.nome_usuario)
        .await
    {
        Ok(u) => u,
        Err(e) => {
            tracing::error!(detalhe = %e, "falha ao buscar usuário no login");
            return pagina_login(
                StatusCode::INTERNAL_SERVER_ERROR,
                input.nome_usuario,
                Some(MENSAGEM_LOGIN_FALHOU),
            );
        }
    };

    let (hash, existe) = match &usuario {
        Some(u) => (u.senha_hash.as_str(), true),
        None => (hash_ficticio(), false),
    };
    let senha_ok = verificar_senha(&input.senha, hash);

    let usuario = match usuario {
        Some(u) if existe && senha_ok => u,
        _ => return falha_de_login(&estado, input.nome_usuario),
    };

    estado
        .limitador_login
        .registrar_sucesso(&input.nome_usuario);
    match emitir_jwt(usuario.id, &estado.config.jwt_secret) {
        Ok(jwt) => (
            jar.add(criar_cookie_sessao(&jwt, estado.config.cookie_secure)),
            Redirect::to("/"),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(detalhe = %e, "falha ao emitir JWT");
            pagina_login(
                StatusCode::INTERNAL_SERVER_ERROR,
                input.nome_usuario,
                Some(MENSAGEM_LOGIN_FALHOU),
            )
        }
    }
}

async fn logout(jar: SignedCookieJar) -> Response {
    (
        jar.remove(remover_cookie_sessao()),
        Redirect::to(ROTA_LOGIN),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use axum::{
        body::{to_bytes, Body},
        http::{header, Request},
    };
    use chrono::Utc;
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::config::Config;
    use crate::models::{Ativo, AtivoValidado, NovoAtivo, Usuario};
    use crate::repository::Repositorio;

    #[derive(Default)]
    struct RepoFake {
        usuarios: Mutex<Vec<Usuario>>,
        falhar: bool,
    }

    #[async_trait]
    impl Repositorio for RepoFake {
        async fn criar_usuario(&self, novo: NovoUsuario) -> Result<Usuario, RepoError> {
            if self.falhar {
                return Err(RepoError::Interno("banco fora".into()));
            }
            let mut us = self.usuarios.lock().unwrap();
            if us
                .iter()
                .any(|u| u.nome_usuario.to_lowercase() == novo.nome_usuario.to_lowercase())
            {
                return Err(RepoError::NomeUsuarioDuplicado);
            }
            let u = Usuario {
                id: Uuid::new_v4(),
                nome_usuario: novo.nome_usuario,
                senha_hash: novo.senha_hash,
                criado_em: Utc::now(),
            };
            us.push(u.clone());
            Ok(u)
        }
        async fn buscar_usuario_por_nome(&self, nome: &str) -> Result<Option<Usuario>, RepoError> {
            if self.falhar {
                return Err(RepoError::Interno("banco fora".into()));
            }
            Ok(self
                .usuarios
                .lock()
                .unwrap()
                .iter()
                .find(|u| u.nome_usuario.to_lowercase() == nome.to_lowercase())
                .cloned())
        }
        async fn buscar_usuario_por_id(&self, id: Uuid) -> Result<Option<Usuario>, RepoError> {
            Ok(self
                .usuarios
                .lock()
                .unwrap()
                .iter()
                .find(|u| u.id == id)
                .cloned())
        }
        async fn criar_ativo(&self, _: NovoAtivo) -> Result<Ativo, RepoError> {
            unimplemented!()
        }
        async fn listar_ativos_do_usuario(&self, _: Uuid) -> Result<Vec<Ativo>, RepoError> {
            unimplemented!()
        }
        async fn buscar_ativo(&self, _: Uuid, _: Uuid) -> Result<Option<Ativo>, RepoError> {
            unimplemented!()
        }
        async fn atualizar_ativo(
            &self,
            _: Uuid,
            _: Uuid,
            _: AtivoValidado,
        ) -> Result<Ativo, RepoError> {
            unimplemented!()
        }
        async fn excluir_ativo(&self, _: Uuid, _: Uuid) -> Result<bool, RepoError> {
            unimplemented!()
        }
        async fn nomes_ativos_do_usuario(&self, _: Uuid) -> Result<Vec<String>, RepoError> {
            unimplemented!()
        }
    }

    fn app(repo: Arc<RepoFake>) -> Router {
        let config = Config {
            database_url: "x".into(),
            jwt_secret: "segredo-de-teste-com-tamanho-suficiente".into(),
            port: 80,
            cookie_secure: false,
        };
        router().with_state(AppState::new(repo, config))
    }

    async fn post_form(app: &Router, uri: &str, corpo: &str, cookie: Option<&str>) -> Response {
        let mut req = Request::builder()
            .method("POST")
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        app.clone()
            .oneshot(req.body(Body::from(corpo.to_owned())).unwrap())
            .await
            .unwrap()
    }

    async fn texto(r: Response) -> String {
        let b = to_bytes(r.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(b.to_vec()).unwrap()
    }

    fn location(r: &Response) -> &str {
        r.headers().get(header::LOCATION).unwrap().to_str().unwrap()
    }

    fn cookie_de_sessao(r: &Response) -> Option<String> {
        r.headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|s| s.starts_with("sessao=") && !s.starts_with("sessao=;"))
            .map(|s| s.split(';').next().unwrap().to_string())
    }

    const CADASTRO_OK: &str = "nome_usuario=Ana&senha=senha1234&confirmacao_senha=senha1234";

    #[tokio::test]
    async fn cadastro_valido_redireciona_para_login() {
        let repo = Arc::new(RepoFake::default());
        let a = app(repo.clone());
        let r = post_form(&a, "/cadastro", CADASTRO_OK, None).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(location(&r), "/login");
        let us = repo.usuarios.lock().unwrap();
        assert_eq!(us.len(), 1);
        assert_ne!(us[0].senha_hash, "senha1234");
    }

    #[tokio::test]
    async fn cadastro_duplicado_sem_caixa_mantem_formulario_sem_senha() {
        let repo = Arc::new(RepoFake::default());
        let a = app(repo.clone());
        post_form(&a, "/cadastro", CADASTRO_OK, None).await;
        let r = post_form(
            &a,
            "/cadastro",
            "nome_usuario=ANA&senha=outrasenha1&confirmacao_senha=outrasenha1",
            None,
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK);
        let t = texto(r).await;
        assert!(t.contains(MENSAGEM_NOME_EM_USO));
        assert!(t.contains("value=\"ANA\""));
        assert!(!t.contains("outrasenha1"));
        assert_eq!(repo.usuarios.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn cadastro_invalido_acumula_erros_e_nao_cria() {
        let repo = Arc::new(RepoFake::default());
        let a = app(repo.clone());
        let r = post_form(
            &a,
            "/cadastro",
            "nome_usuario=%3C%3C&senha=curta&confirmacao_senha=outra",
            None,
        )
        .await;
        let t = texto(r).await;
        assert!(t.contains("entre 3 e 32"));
        assert!(t.contains("entre 8 e 128"));
        assert!(t.contains(MENSAGEM_SENHAS_DIFERENTES));
        assert!(t.contains("value=\"&lt;&lt;\"") || t.contains("value=\"&#60;&#60;\""));
        assert!(repo.usuarios.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn cadastro_com_confirmacao_diferente_e_rejeitado() {
        let repo = Arc::new(RepoFake::default());
        let a = app(repo.clone());
        let r = post_form(
            &a,
            "/cadastro",
            "nome_usuario=Ana&senha=senha1234&confirmacao_senha=senha12345",
            None,
        )
        .await;
        assert!(texto(r).await.contains(MENSAGEM_SENHAS_DIFERENTES));
        assert!(repo.usuarios.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn cadastro_com_falha_interna_mostra_falha_temporaria() {
        let repo = Arc::new(RepoFake {
            falhar: true,
            ..Default::default()
        });
        let a = app(repo);
        let r = post_form(&a, "/cadastro", CADASTRO_OK, None).await;
        assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let t = texto(r).await;
        assert!(t.contains(MENSAGEM_CADASTRO_FALHOU));
        assert!(t.contains("value=\"Ana\""));
        assert!(!t.contains("senha1234"));
        assert!(!t.contains("banco fora"));
    }

    #[tokio::test]
    async fn login_correto_define_cookie_e_redireciona_e_logout_remove() {
        let repo = Arc::new(RepoFake::default());
        let a = app(repo);
        post_form(&a, "/cadastro", CADASTRO_OK, None).await;

        let r = post_form(&a, "/login", "nome_usuario=ana&senha=senha1234", None).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(location(&r), "/");
        let cookie = cookie_de_sessao(&r).expect("cookie de sessão");
        let set = r
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_lowercase();
        assert!(set.contains("httponly") && set.contains("samesite=lax"));

        // Já autenticado: GET /login redireciona para o Dashboard.
        let req = Request::builder()
            .uri("/login")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        let r = a.clone().oneshot(req).await.unwrap();
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(location(&r), "/");

        let r = post_form(&a, "/logout", "", Some(&cookie)).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(location(&r), "/login");
        let set = r
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_lowercase();
        assert!(set.starts_with("sessao=;") || set.contains("max-age=0"));
    }

    #[tokio::test]
    async fn login_invalido_usa_mesma_mensagem_e_nao_define_cookie() {
        let repo = Arc::new(RepoFake::default());
        let a = app(repo);
        post_form(&a, "/cadastro", CADASTRO_OK, None).await;

        let longo = "x".repeat(257);
        let corpos = [
            "nome_usuario=ana&senha=errada123".to_string(),
            "nome_usuario=naoexiste&senha=senha1234".to_string(),
            "nome_usuario=&senha=".to_string(),
            format!("nome_usuario=ana&senha={longo}"),
        ];
        for c in corpos {
            let r = post_form(&a, "/login", &c, None).await;
            assert_eq!(r.status(), StatusCode::OK, "{c}");
            assert!(r.headers().get(header::SET_COOKIE).is_none(), "{c}");
            assert!(texto(r).await.contains(MENSAGEM_LOGIN_INVALIDO), "{c}");
        }
    }

    #[tokio::test]
    async fn cinco_falhas_bloqueiam_ate_com_senha_correta_sem_afetar_outro_usuario() {
        let repo = Arc::new(RepoFake::default());
        let a = app(repo);
        post_form(&a, "/cadastro", CADASTRO_OK, None).await;
        post_form(
            &a,
            "/cadastro",
            "nome_usuario=Bia&senha=senha5678&confirmacao_senha=senha5678",
            None,
        )
        .await;

        for _ in 0..5 {
            let r = post_form(&a, "/login", "nome_usuario=Ana&senha=errada123", None).await;
            assert_eq!(r.status(), StatusCode::OK);
        }
        // 6ª tentativa com a senha correta (e caixa/espaços diferentes): bloqueada.
        let r = post_form(&a, "/login", "nome_usuario=+ANA+&senha=senha1234", None).await;
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(r.headers().get(header::SET_COOKIE).is_none());
        assert!(texto(r).await.contains(MENSAGEM_LOGIN_BLOQUEADO));

        // Outro usuário não é afetado.
        let r = post_form(&a, "/login", "nome_usuario=Bia&senha=senha5678", None).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
    }

    #[tokio::test]
    async fn bloqueio_de_usuario_inexistente_tem_a_mesma_resposta() {
        let a = app(Arc::new(RepoFake::default()));
        for _ in 0..5 {
            post_form(
                &a,
                "/login",
                "nome_usuario=fantasma&senha=qualquer123",
                None,
            )
            .await;
        }
        let r = post_form(
            &a,
            "/login",
            "nome_usuario=fantasma&senha=qualquer123",
            None,
        )
        .await;
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(texto(r).await.contains(MENSAGEM_LOGIN_BLOQUEADO));
    }

    #[tokio::test]
    async fn login_com_sucesso_zera_o_contador() {
        let a = app(Arc::new(RepoFake::default()));
        post_form(&a, "/cadastro", CADASTRO_OK, None).await;
        for _ in 0..4 {
            post_form(&a, "/login", "nome_usuario=Ana&senha=errada123", None).await;
        }
        let r = post_form(&a, "/login", "nome_usuario=Ana&senha=senha1234", None).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        for _ in 0..4 {
            let r = post_form(&a, "/login", "nome_usuario=Ana&senha=errada123", None).await;
            assert_eq!(r.status(), StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn get_login_e_cadastro_exibem_formularios() {
        let a = app(Arc::new(RepoFake::default()));
        for uri in ["/login", "/cadastro"] {
            let r = a
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(r.status(), StatusCode::OK);
            assert!(texto(r).await.contains("<form"));
        }
    }
}
