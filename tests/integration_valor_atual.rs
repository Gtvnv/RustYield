//! Integração (PostgreSQL real): edição rápida do valor atual.

mod common;

use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use common::db::TestApp;
use rust_decimal::Decimal;
use uuid::Uuid;

const SENHA: &str = "senha-segura-123";

async fn sessao(app: &TestApp, nome: &str) -> (String, String) {
    let cookie = app.cadastrar_e_logar(nome, SENHA).await;
    let csrf = app.obter_csrf(&cookie).await;
    (cookie, csrf)
}

async fn criar(app: &TestApp, cookie: &str, csrf: &str, nome: &str) -> Uuid {
    let r = app
        .post_form(
            "/ativos",
            &[
                ("csrf_token", csrf),
                ("nome", nome),
                ("tipo", "Acao"),
                ("quantidade", "10,5"),
                ("preco_medio", "30.25"),
                ("valor_atual", "35.00"),
                ("data_aquisicao", "2024-01-10"),
            ],
            Some(cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.corpo);
    let (id,): (Uuid,) = sqlx::query_as("SELECT id FROM ativos WHERE nome = $1")
        .bind(nome)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    id
}

type Linha = (
    String,
    String,
    Decimal,
    Decimal,
    Option<Decimal>,
    NaiveDate,
    DateTime<Utc>,
);

async fn linha(app: &TestApp, id: Uuid) -> Linha {
    sqlx::query_as(
        "SELECT nome, tipo::text, quantidade, preco_medio, valor_atual, data_aquisicao, criado_em \
         FROM ativos WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&app.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn dono_ve_formulario_e_alheio_recebe_404() {
    let app = TestApp::novo().await;
    let (ana, csrf_ana) = sessao(&app, "ana").await;
    let (bia, _) = sessao(&app, "bia").await;
    let id = criar(&app, &ana, &csrf_ana, "PETR4").await;
    let uri = format!("/ativos/{id}/valor-atual");

    let r = app.get(&uri, Some(&ana)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.corpo);
    assert!(r.corpo.contains("name=\"csrf_token\""));

    let alheio = app.get(&uri, Some(&bia)).await;
    let inexistente = app
        .get(
            &format!("/ativos/{}/valor-atual", Uuid::new_v4()),
            Some(&bia),
        )
        .await;
    assert_eq!(alheio.status, StatusCode::NOT_FOUND);
    assert_eq!(inexistente.status, StatusCode::NOT_FOUND);
    assert_eq!(alheio.corpo, inexistente.corpo);

    let dash = app.get("/", Some(&ana)).await;
    assert!(dash.corpo.contains(&format!("/ativos/{id}/valor-atual")));
}

#[tokio::test]
async fn sem_token_retorna_403_e_nao_altera() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    let id = criar(&app, &cookie, &csrf, "PETR4").await;
    let uri = format!("/ativos/{id}/valor-atual");

    let r = app
        .post_form(&uri, &[("valor_atual", "99")], Some(&cookie))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = app
        .post_form(
            &uri,
            &[("csrf_token", "errado"), ("valor_atual", "99")],
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(linha(&app, id).await.4, Some(Decimal::new(3500, 2)));
}

#[tokio::test]
async fn atualiza_preservando_campos_e_vazio_vira_indisponivel() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    let id = criar(&app, &cookie, &csrf, "PETR4").await;
    let antes = linha(&app, id).await;
    let uri = format!("/ativos/{id}/valor-atual");

    let r = app
        .post_form(
            &uri,
            &[("csrf_token", &csrf), ("valor_atual", "41,75")],
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.corpo);
    assert_eq!(r.location(), Some("/?sucesso=atualizado"));
    let depois = linha(&app, id).await;
    assert_eq!(depois.4, Some(Decimal::new(4175, 2)));
    assert_eq!(
        (&depois.0, &depois.1, depois.2, depois.3),
        (&antes.0, &antes.1, antes.2, antes.3)
    );
    assert_eq!(depois.5, antes.5);
    assert_eq!(depois.6, antes.6);

    let r = app
        .post_form(
            &uri,
            &[("csrf_token", &csrf), ("valor_atual", "")],
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let fim = linha(&app, id).await;
    assert_eq!(fim.4, None);
    assert_eq!(fim.6, antes.6);

    let r = app
        .post_form(
            &uri,
            &[("csrf_token", &csrf), ("valor_atual", "abc")],
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.corpo.contains("class=\"erro-campo\""));
    assert_eq!(linha(&app, id).await.4, None);
}
