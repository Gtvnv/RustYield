//! Testes de integração de CSRF (Requirement 11.7) contra PostgreSQL real.

mod common;

use axum::http::StatusCode;
use common::db::{codificar_form, TestApp};

/// Altera o token mantendo o formato (troca o último caractere).
fn adulterar(token: &str) -> String {
    let mut t = token.to_string();
    let ultimo = t.pop().expect("token vazio");
    t.push(if ultimo == 'A' { 'B' } else { 'A' });
    t
}

fn campos<'a>(csrf: Option<&'a str>, nome: &'a str) -> Vec<(&'a str, &'a str)> {
    let mut v = Vec::new();
    if let Some(c) = csrf {
        v.push(("csrf_token", c));
    }
    v.extend([
        ("nome", nome),
        ("tipo", "Acao"),
        ("quantidade", "10"),
        ("preco_medio", "30,25"),
        ("valor_atual", ""),
        ("data_aquisicao", "2024-01-10"),
    ]);
    v
}

async fn contar(app: &TestApp) -> i64 {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM ativos")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    n
}

async fn nome_e_id(app: &TestApp) -> (String, String) {
    sqlx::query_as("SELECT nome, id::text FROM ativos LIMIT 1")
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

/// Cria um ativo com token válido e devolve o id.
async fn semear(app: &TestApp, cookie: &str, csrf: &str, nome: &str) -> String {
    let r = app
        .post_form("/ativos", &campos(Some(csrf), nome), Some(cookie))
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.corpo);
    nome_e_id(app).await.1
}

#[tokio::test]
async fn criacao_sem_token_ou_com_token_alterado_retorna_403() {
    let app = TestApp::novo().await;
    let cookie = app.cadastrar_e_logar("CsrfCriar", "senha-segura-123").await;
    let csrf = app.obter_csrf(&cookie).await;
    let alterado = adulterar(&csrf);

    let sem = app
        .post_form("/ativos", &campos(None, "PETR4"), Some(&cookie))
        .await;
    assert_eq!(sem.status, StatusCode::FORBIDDEN);
    let vazio = app
        .post_form("/ativos", &campos(Some(""), "PETR4"), Some(&cookie))
        .await;
    assert_eq!(vazio.status, StatusCode::FORBIDDEN);
    let alt = app
        .post_form("/ativos", &campos(Some(&alterado), "PETR4"), Some(&cookie))
        .await;
    assert_eq!(alt.status, StatusCode::FORBIDDEN);

    assert_eq!(contar(&app).await, 0);
}

#[tokio::test]
async fn criacao_com_token_valido_persiste() {
    let app = TestApp::novo().await;
    let cookie = app.cadastrar_e_logar("CsrfOk", "senha-segura-123").await;
    let csrf = app.obter_csrf(&cookie).await;

    let r = app
        .post_form("/ativos", &campos(Some(&csrf), "PETR4"), Some(&cookie))
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/?sucesso=criado"));
    assert_eq!(contar(&app).await, 1);
}

#[tokio::test]
async fn edicao_sem_token_ou_com_token_alterado_retorna_403_e_nao_altera() {
    let app = TestApp::novo().await;
    let cookie = app
        .cadastrar_e_logar("CsrfEditar", "senha-segura-123")
        .await;
    let csrf = app.obter_csrf(&cookie).await;
    let id = semear(&app, &cookie, &csrf, "VALE3").await;
    let uri = format!("/ativos/{id}");
    let alterado = adulterar(&csrf);

    let sem = app
        .post_form(&uri, &campos(None, "Alterado"), Some(&cookie))
        .await;
    assert_eq!(sem.status, StatusCode::FORBIDDEN);
    let alt = app
        .post_form(&uri, &campos(Some(&alterado), "Alterado"), Some(&cookie))
        .await;
    assert_eq!(alt.status, StatusCode::FORBIDDEN);

    assert_eq!(contar(&app).await, 1);
    assert_eq!(nome_e_id(&app).await.0, "VALE3");
}

#[tokio::test]
async fn edicao_com_token_valido_altera() {
    let app = TestApp::novo().await;
    let cookie = app
        .cadastrar_e_logar("CsrfEditarOk", "senha-segura-123")
        .await;
    let csrf = app.obter_csrf(&cookie).await;
    let id = semear(&app, &cookie, &csrf, "VALE3").await;

    let r = app
        .post_form(
            &format!("/ativos/{id}"),
            &campos(Some(&csrf), "VALE3 Novo"),
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/?sucesso=atualizado"));
    assert_eq!(nome_e_id(&app).await.0, "VALE3 Novo");
}

#[tokio::test]
async fn exclusao_sem_token_ou_com_token_alterado_retorna_403_e_nao_exclui() {
    let app = TestApp::novo().await;
    let cookie = app
        .cadastrar_e_logar("CsrfExcluir", "senha-segura-123")
        .await;
    let csrf = app.obter_csrf(&cookie).await;
    let id = semear(&app, &cookie, &csrf, "ITUB4").await;
    let uri = format!("/ativos/{id}/excluir");
    let alterado = adulterar(&csrf);

    let sem = app.post_form_bruto(&uri, "", Some(&cookie)).await;
    assert_eq!(sem.status, StatusCode::FORBIDDEN);
    let alt = app
        .post_form_bruto(
            &uri,
            &codificar_form(&[("csrf_token", &alterado)]),
            Some(&cookie),
        )
        .await;
    assert_eq!(alt.status, StatusCode::FORBIDDEN);

    assert_eq!(contar(&app).await, 1);
}

#[tokio::test]
async fn exclusao_com_token_valido_remove() {
    let app = TestApp::novo().await;
    let cookie = app
        .cadastrar_e_logar("CsrfExcluirOk", "senha-segura-123")
        .await;
    let csrf = app.obter_csrf(&cookie).await;
    let id = semear(&app, &cookie, &csrf, "ITUB4").await;

    let r = app
        .post_form(
            &format!("/ativos/{id}/excluir"),
            &[("csrf_token", &csrf)],
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/?sucesso=excluido"));
    assert_eq!(contar(&app).await, 0);
}
