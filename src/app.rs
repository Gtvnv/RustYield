//! Construção do Router e middlewares.

use std::sync::Arc;

use axum::{
    extract::FromRef,
    http::{header, HeaderValue},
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

/// Estado compartilhado da aplicação.
#[derive(Clone)]
pub struct AppState {
    pub repo: Arc<dyn Repositorio>,
    pub config: Config,
    /// Chave de assinatura dos cookies, derivada de `config.jwt_secret`.
    pub key: Key,
}

impl AppState {
    pub fn new(repo: Arc<dyn Repositorio>, config: Config) -> Self {
        let key = derivar_chave_cookie(&config.jwt_secret);
        Self { repo, config, key }
    }
}

/// Deriva de forma determinística os 64 bytes exigidos por `Key` a partir do
/// segredo, sem depender do tamanho dele.
fn derivar_chave_cookie(segredo: &str) -> Key {
    let mut bytes = Vec::with_capacity(64);
    for rotulo in ["rustyield:cookie:assinatura:", "rustyield:cookie:criptografia:"] {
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

async fn nao_encontrado() -> AppError {
    AppError::NaoEncontrado("Página não encontrada")
}

/// Monta o roteador completo da aplicação.
pub fn criar_router(state: AppState) -> Router {
    Router::new()
        .route("/static/estilo.css", get(estilo))
        .merge(routes::auth::router())
        .merge(routes::ativos::router())
        .merge(routes::dashboard::router())
        .fallback(nao_encontrado)
        .with_state(state)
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
            .oneshot(Request::builder().uri("/static/estilo.css").body(Body::empty()).unwrap())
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
}
