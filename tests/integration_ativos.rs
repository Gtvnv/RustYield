//! Integração (PostgreSQL real): criar, listar, editar e excluir ativos.
//!
//! Requirements: 12.3, 5.2, 5.8, 5.9, 6.2, 6.4, 6.5, 7.1, 7.4, 9.2, 9.6, 9.8, 11.1.

mod common;

use axum::http::StatusCode;
use common::db::{Resposta, TestApp};
use rustyield::finance::{AVISO_ORDENACAO_INVALIDA, AVISO_TIPO_INVALIDO};
use rustyield::validation::ativo::MSG_NOME_DUPLICADO;
use uuid::Uuid;

const SENHA: &str = "senha-segura-123";

/// Cadastra e loga um usuário; devolve (cookie, csrf).
async fn sessao(app: &TestApp, nome: &str) -> (String, String) {
    let cookie = app.cadastrar_e_logar(nome, SENHA).await;
    let csrf = app.obter_csrf(&cookie).await;
    (cookie, csrf)
}

fn campos<'a>(csrf: &'a str, nome: &'a str, tipo: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("csrf_token", csrf),
        ("nome", nome),
        ("tipo", tipo),
        ("quantidade", "10,5"),
        ("preco_medio", "30.25"),
        ("valor_atual", "35.00"),
        ("data_aquisicao", "2024-01-10"),
    ]
}

async fn criar(app: &TestApp, cookie: &str, csrf: &str, nome: &str, tipo: &str) -> Resposta {
    app.post_form("/ativos", &campos(csrf, nome, tipo), Some(cookie))
        .await
}

async fn id_do_ativo(app: &TestApp, nome: &str) -> Uuid {
    let (id,): (Uuid,) = sqlx::query_as("SELECT id FROM ativos WHERE nome = $1")
        .bind(nome)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    id
}

async fn total_ativos(app: &TestApp) -> i64 {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM ativos")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    n
}

#[tokio::test]
async fn cria_ativo_valido_persiste_e_redireciona() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;

    let r = criar(&app, &cookie, &csrf, "PETR4", "Acao").await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.corpo);
    assert_eq!(r.location(), Some("/?sucesso=criado"));
    assert_eq!(total_ativos(&app).await, 1);

    let d = app.get("/?sucesso=criado", Some(&cookie)).await;
    assert_eq!(d.status, StatusCode::OK);
    assert!(d.corpo.contains("Ativo criado com sucesso"));
    assert!(d.corpo.contains("PETR4"));
}

#[tokio::test]
async fn cria_ativo_invalido_mostra_todos_os_erros_e_nao_persiste() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;

    let r = app
        .post_form(
            "/ativos",
            &[
                ("csrf_token", &csrf),
                ("nome", ""),
                ("tipo", "X"),
                ("quantidade", "abc"),
                ("preco_medio", "0"),
                ("valor_atual", "-1"),
                ("data_aquisicao", ""),
            ],
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        r.corpo.matches("class=\"erro-campo\"").count(),
        6,
        "{}",
        r.corpo
    );
    assert!(r.corpo.contains("value=\"abc\""));
    assert_eq!(total_ativos(&app).await, 0);
}

#[tokio::test]
async fn nome_duplicado_e_rejeitado_sem_diferenciar_caixa() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    assert_eq!(
        criar(&app, &cookie, &csrf, "PETR4", "Acao").await.status,
        StatusCode::SEE_OTHER
    );

    let r = criar(&app, &cookie, &csrf, "petr4", "FII").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.corpo.contains(MSG_NOME_DUPLICADO));
    assert_eq!(total_ativos(&app).await, 1);
}

#[tokio::test]
async fn edicao_valida_atualiza_e_preserva_criado_em() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    criar(&app, &cookie, &csrf, "VALE3", "Acao").await;
    let id = id_do_ativo(&app, "VALE3").await;

    let (criado_antes, atualizado_antes): (
        chrono::DateTime<chrono::Utc>,
        chrono::DateTime<chrono::Utc>,
    ) = sqlx::query_as("SELECT criado_em, atualizado_em FROM ativos WHERE id = $1")
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .unwrap();

    // Formulário de edição exibe os valores atuais.
    let f = app
        .get(&format!("/ativos/{id}/editar"), Some(&cookie))
        .await;
    assert_eq!(f.status, StatusCode::OK);
    assert!(f.corpo.contains("value=\"VALE3\""));

    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let mut c = campos(&csrf, "VALE3", "FII");
    c[3] = ("quantidade", "20");
    let r = app
        .post_form(&format!("/ativos/{id}"), &c, Some(&cookie))
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.corpo);
    assert_eq!(r.location(), Some("/?sucesso=atualizado"));

    let (tipo, qtd, criado, atualizado): (
        String,
        String,
        chrono::DateTime<chrono::Utc>,
        chrono::DateTime<chrono::Utc>,
    ) = sqlx::query_as(
        "SELECT tipo::text, quantidade::text, criado_em, atualizado_em FROM ativos WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(tipo, "FII");
    assert!(qtd.starts_with("20"), "quantidade: {qtd}");
    assert_eq!(criado, criado_antes);
    assert!(atualizado >= atualizado_antes);
}

#[tokio::test]
async fn edicao_de_ativo_inexistente_retorna_404() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    let id = Uuid::new_v4();

    let g = app
        .get(&format!("/ativos/{id}/editar"), Some(&cookie))
        .await;
    assert_eq!(g.status, StatusCode::NOT_FOUND);

    let r = app
        .post_form(
            &format!("/ativos/{id}"),
            &campos(&csrf, "X", "Acao"),
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert!(r.corpo.contains("Ativo não encontrado"));
    assert_eq!(total_ativos(&app).await, 0);
}

#[tokio::test]
async fn exclusao_remove_ativo_e_inexistente_retorna_404() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    criar(&app, &cookie, &csrf, "VALE3", "Acao").await;
    let id = id_do_ativo(&app, "VALE3").await;

    let r = app
        .post_form(
            &format!("/ativos/{id}/excluir"),
            &[("csrf_token", &csrf)],
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/?sucesso=excluido"));
    assert_eq!(total_ativos(&app).await, 0);

    let r = app
        .post_form(
            &format!("/ativos/{id}/excluir"),
            &[("csrf_token", &csrf)],
            Some(&cookie),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn confirmacao_de_exclusao_200_para_dono_404_para_outro_e_exclui_apos_post() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    let (cookie_b, _) = sessao(&app, "bia").await;
    criar(&app, &cookie, &csrf, "VALE3", "Acao").await;
    let id = id_do_ativo(&app, "VALE3").await;
    let uri = format!("/ativos/{id}/excluir");

    let g = app.get(&uri, Some(&cookie)).await;
    assert_eq!(g.status, StatusCode::OK);
    assert!(g.corpo.contains("VALE3"));
    assert!(g
        .corpo
        .contains(&format!("name=\"csrf_token\" value=\"{csrf}\"")));
    assert_eq!(total_ativos(&app).await, 1);

    let outro = app.get(&uri, Some(&cookie_b)).await;
    assert_eq!(outro.status, StatusCode::NOT_FOUND);
    let inexistente = app
        .get(
            &format!("/ativos/{}/excluir", Uuid::new_v4()),
            Some(&cookie_b),
        )
        .await;
    assert_eq!(inexistente.status, StatusCode::NOT_FOUND);
    assert_eq!(outro.corpo, inexistente.corpo);

    let r = app
        .post_form(&uri, &[("csrf_token", &csrf)], Some(&cookie))
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/?sucesso=excluido"));
    assert_eq!(total_ativos(&app).await, 0);
}

#[tokio::test]
async fn listagem_vem_ordenada_por_nome_sem_diferenciar_caixa() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    for n in ["beta", "Alfa", "charlie"] {
        criar(&app, &cookie, &csrf, n, "Acao").await;
    }
    let d = app.get("/", Some(&cookie)).await;
    let p = |n: &str| d.corpo.find(&format!("<td>{n}</td>")).unwrap();
    assert!(p("Alfa") < p("beta") && p("beta") < p("charlie"));
}

#[tokio::test]
async fn filtro_e_ordenacao_invalidos_exibem_avisos_e_listam_tudo() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    criar(&app, &cookie, &csrf, "Acao1", "Acao").await;
    criar(&app, &cookie, &csrf, "Fii1", "FII").await;

    let d = app.get("/?tipo=XYZ&ordem=lixo", Some(&cookie)).await;
    assert_eq!(d.status, StatusCode::OK);
    assert!(d.corpo.contains(AVISO_TIPO_INVALIDO));
    assert!(d.corpo.contains(AVISO_ORDENACAO_INVALIDA));
    assert!(d.corpo.contains("<td>Acao1</td>") && d.corpo.contains("<td>Fii1</td>"));

    let f = app.get("/?tipo=FII", Some(&cookie)).await;
    assert!(f.corpo.contains("<td>Fii1</td>"));
    assert!(!f.corpo.contains("<td>Acao1</td>"));
    assert!(!f.corpo.contains(AVISO_TIPO_INVALIDO));
}

#[tokio::test]
async fn dashboard_com_carteira_vazia() {
    let app = TestApp::novo().await;
    let (cookie, _) = sessao(&app, "ana").await;
    let d = app.get("/", Some(&cookie)).await;
    assert_eq!(d.status, StatusCode::OK);
    assert!(d.corpo.contains("R$ 0,00"));
    assert!(d.corpo.contains("0,00%"));
    assert!(d.corpo.contains("/ativos/novo"));
    assert!(!d.corpo.contains("<table"));
}

#[tokio::test]
async fn nome_com_html_e_escapado_no_dashboard_e_no_formulario() {
    let app = TestApp::novo().await;
    let (cookie, csrf) = sessao(&app, "ana").await;
    let nome = "<script>alert(1)</script>";
    let r = criar(&app, &cookie, &csrf, nome, "Acao").await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.corpo);

    let d = app.get("/", Some(&cookie)).await;
    assert!(!d.corpo.contains(nome));
    assert!(!d.corpo.contains("<script>alert"));
    assert!(d.corpo.contains("&#60;script&#62;") || d.corpo.contains("&lt;script&gt;"));

    let id = id_do_ativo(&app, nome).await;
    let f = app
        .get(&format!("/ativos/{id}/editar"), Some(&cookie))
        .await;
    assert!(!f.corpo.contains(nome));
    assert!(f.corpo.contains("&#60;script&#62;") || f.corpo.contains("&lt;script&gt;"));

    // Reexibição de formulário inválido também escapa.
    let inv = app
        .post_form(
            "/ativos",
            &[("csrf_token", &csrf), ("nome", "<b>x</b>"), ("tipo", "Z")],
            Some(&cookie),
        )
        .await;
    assert!(!inv.corpo.contains("<b>x</b>"));
}
