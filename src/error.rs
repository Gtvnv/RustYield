//! `AppError` e conversão para respostas HTTP.

use axum::{
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use askama::Template;
use thiserror::Error;

/// Mensagem genérica exibida em erros internos (sem detalhes técnicos).
pub const MENSAGEM_ERRO_INTERNO: &str =
    "Ocorreu um erro interno. Tente novamente mais tarde.";

/// Erro de validação associado a um campo de formulário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErroCampo {
    pub campo: &'static str,
    pub mensagem: String,
}

/// Conjunto de erros de validação acumulados.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ErrosValidacao(pub Vec<ErroCampo>);

impl ErrosValidacao {
    pub fn novo() -> Self {
        Self::default()
    }

    pub fn adicionar(&mut self, campo: &'static str, mensagem: impl Into<String>) {
        self.0.push(ErroCampo {
            campo,
            mensagem: mensagem.into(),
        });
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Retorna a mensagem do primeiro erro do campo, se houver.
    pub fn mensagem_do_campo(&self, campo: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|e| e.campo == campo)
            .map(|e| e.mensagem.as_str())
    }
}

impl std::fmt::Display for ErrosValidacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} erro(s) de validação", self.0.len())
    }
}

impl std::error::Error for ErrosValidacao {}

/// Erro de aplicação convertido em resposta HTTP.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("erro de validação: {0}")]
    Validacao(ErrosValidacao),
    /// Recurso não encontrado; o texto é a mensagem exibida ao usuário
    /// (ex.: "Ativo não encontrado", "Página não encontrada").
    #[error("não encontrado: {0}")]
    NaoEncontrado(&'static str),
    #[error("acesso negado")]
    NaoAutorizado,
    /// Detalhe técnico: apenas registrado em log, nunca exibido.
    #[error("erro interno: {0}")]
    Interno(String),
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Interno(e.to_string())
    }
}

/// Escapa `<`, `>`, `&`, `"` e `'`.
fn escapar(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len());
    for c in texto.chars() {
        match c {
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '&' => s.push_str("&amp;"),
            '"' => s.push_str("&quot;"),
            '\'' => s.push_str("&#x27;"),
            _ => s.push(c),
        }
    }
    s
}

#[derive(askama::Template)]
#[template(path = "erro.html")]
struct PaginaErro<'a> {
    titulo: &'a str,
    mensagem: &'a str,
}

fn pagina_erro(titulo: &str, mensagem: &str) -> Html<String> {
    match (PaginaErro { titulo, mensagem }).render() {
        Ok(html) => Html(html),
        Err(e) => {
            tracing::error!(detalhe = %e, "falha ao renderizar a página de erro");
            Html(format!("<h1>{}</h1>", escapar(titulo)))
        }
    }
}
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::Validacao(erros) => {
                let itens: String = erros
                    .0
                    .iter()
                    .map(|e| format!("<li>{}</li>", escapar(&e.mensagem)))
                    .collect();
                let html = format!(
                    "<!DOCTYPE html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\">\
                     <title>Dados inválidos</title></head><body><main>\
                     <h1>Dados inválidos</h1><ul>{itens}</ul></main></body></html>"
                );
                (StatusCode::OK, Html(html)).into_response()
            }
            AppError::NaoEncontrado(msg) => (
                StatusCode::NOT_FOUND,
                pagina_erro("Não encontrado", msg),
            )
                .into_response(),
            AppError::NaoAutorizado => (
                StatusCode::FORBIDDEN,
                pagina_erro("Acesso negado", "Acesso negado."),
            )
                .into_response(),
            AppError::Interno(detalhe) => {
                tracing::error!(detalhe = %detalhe, "erro interno do servidor");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    pagina_erro("Erro interno", MENSAGEM_ERRO_INTERNO),
                )
                    .into_response()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    async fn corpo(r: Response) -> String {
        let b = to_bytes(r.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(b.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn interno_retorna_500_sem_detalhe() {
        let r = AppError::Interno("conexão /var/db falhou: senha=xyz".into()).into_response();
        assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let c = corpo(r).await;
        assert!(c.contains(MENSAGEM_ERRO_INTERNO));
        assert!(!c.contains("/var/db"));
        assert!(!c.contains("xyz"));
    }

    #[tokio::test]
    async fn nao_encontrado_retorna_404_com_link_inicial() {
        let r = AppError::NaoEncontrado("Página não encontrada").into_response();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        let c = corpo(r).await;
        assert!(c.contains("Página não encontrada"));
        assert!(c.contains("href=\"/\""));
    }

    #[tokio::test]
    async fn nao_autorizado_retorna_403() {
        let r = AppError::NaoAutorizado.into_response();
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn validacao_retorna_200_e_escapa_mensagens() {
        let mut e = ErrosValidacao::novo();
        e.adicionar("nome", "<b>inválido</b>");
        let r = AppError::Validacao(e).into_response();
        assert_eq!(r.status(), StatusCode::OK);
        let c = corpo(r).await;
        assert!(c.contains("&lt;b&gt;inválido&lt;/b&gt;"));
    }
}
