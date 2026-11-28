//! Sessão e Dashboard: nome exibido e sessão de usuário removido (PostgreSQL real).
//!
//! **Validates: Requirements 12.3, 12.7, 3.5**

mod common;

use axum::http::{header, StatusCode};
use common::db::TestApp;

const SENHA: &str = "senha-segura-123";

#[tokio::test]
async fn dashboard_exibe_o_nome_do_usuario_logado() {
    let app = TestApp::novo().await;
    let cookie = app.cadastrar_e_logar("MariaSessao", SENHA).await;

    let r = app.get("/", Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(
        r.corpo
            .contains("<span class=\"nome-usuario\">MariaSessao</span>"),
        "nome do usuário ausente no Dashboard"
    );
}

#[tokio::test]
async fn sessao_de_usuario_removido_e_tratada_como_visitante() {
    let app = TestApp::novo().await;
    let cookie = app.cadastrar_e_logar("Removido", SENHA).await;
    assert_eq!(app.get("/", Some(&cookie)).await.status, StatusCode::OK);

    sqlx::query("DELETE FROM usuarios WHERE nome_usuario = 'Removido'")
        .execute(&app.pool)
        .await
        .unwrap();

    let r = app.get("/", Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/login"));

    let remocao = r
        .headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(str::to_lowercase)
        .find(|s| s.starts_with("sessao="))
        .expect("Set-Cookie de remoção da sessão ausente");
    assert!(
        remocao.starts_with("sessao=;") || remocao.contains("max-age=0"),
        "cookie não foi removido: {remocao}"
    );
}
