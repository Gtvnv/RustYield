//! Integração: cabeçalhos de segurança, /health, limite de corpo e script externo do dashboard.
mod common;

use axum::http::{header, StatusCode};
use common::db::TestApp;

#[tokio::test]
async fn health_ok_e_cabecalhos_em_rotas_reais() {
    let app = TestApp::novo().await;
    let r = app.get("/health", None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.corpo, "ok");
    for uri in ["/health", "/login", "/nao-existe"] {
        let r = app.get(uri, None).await;
        assert_eq!(r.headers[header::X_FRAME_OPTIONS], "DENY", "{uri}");
        assert_eq!(
            r.headers[header::X_CONTENT_TYPE_OPTIONS],
            "nosniff",
            "{uri}"
        );
        assert_eq!(r.headers[header::REFERRER_POLICY], "same-origin", "{uri}");
        assert!(
            r.headers.contains_key(header::CONTENT_SECURITY_POLICY),
            "{uri}"
        );
    }
}

#[tokio::test]
async fn corpo_grande_em_rota_real_retorna_413() {
    let app = TestApp::novo().await;
    let corpo = format!("nome_usuario=a&senha={}", "x".repeat(70 * 1024));
    let r = app.post_form_bruto("/login", &corpo, None).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn dashboard_usa_script_externo_sem_handler_inline() {
    let app = TestApp::novo().await;
    let cookie = app.cadastrar_e_logar("Seguro", "senha-segura-123").await;
    let csrf = app.obter_csrf(&cookie).await;
    let r = app
        .post_form(
            "/ativos",
            &[
                ("csrf_token", csrf.as_str()),
                ("nome", "PETR4"),
                ("tipo", "Acao"),
                ("quantidade", "10"),
                ("preco_medio", "30,25"),
                ("valor_atual", "35,00"),
                ("data_aquisicao", "2024-01-10"),
            ],
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let d = app.get("/", Some(&cookie)).await;
    assert_eq!(d.status, StatusCode::OK);
    assert!(d.corpo.contains("/excluir\""));
    assert!(!d.corpo.contains("<script"));
    assert!(!d.corpo.contains("onsubmit"));
    let js = app.get("/static/app.js", None).await;
    assert_eq!(js.status, StatusCode::NOT_FOUND);
}
