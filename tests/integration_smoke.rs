//! Teste de fumaça da infraestrutura de integração (PostgreSQL real).

mod common;

use axum::http::StatusCode;
use common::db::TestApp;

#[tokio::test]
async fn cadastra_loga_abre_formulario_e_extrai_csrf() {
    let app = TestApp::novo().await;

    let cookie = app.cadastrar_e_logar("Smoke", "senha-segura-123").await;
    assert!(cookie.starts_with("sessao="));

    let csrf = app.obter_csrf(&cookie).await;
    assert!(!csrf.is_empty());

    // Sem sessão, /ativos/novo não é acessível.
    let r = app.get("/ativos/novo", None).await;
    assert_ne!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn banco_e_limpo_entre_casos() {
    let app = TestApp::novo().await;
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM usuarios")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
    app.cadastrar_usuario("Outro", "senha-segura-123").await;
}
