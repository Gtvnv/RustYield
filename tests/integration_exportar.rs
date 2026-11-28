//! Exportação CSV da carteira (PostgreSQL real).
//!
//! Requisitos: 7.2, 11.3.

mod common;

use axum::http::{header, StatusCode};
use common::db::TestApp;

const SENHA: &str = "senha-segura-123";

async fn criar_ativo(app: &TestApp, cookie: &str, nome: &str, tipo: &str, valor_atual: &str) {
    let csrf = app.obter_csrf(cookie).await;
    let r = app
        .post_form(
            "/ativos",
            &[
                ("csrf_token", csrf.as_str()),
                ("nome", nome),
                ("tipo", tipo),
                ("quantidade", "10"),
                ("preco_medio", "30,25"),
                ("valor_atual", valor_atual),
                ("data_aquisicao", "2024-01-10"),
            ],
            Some(cookie),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::SEE_OTHER,
        "criação falhou: {}",
        r.corpo
    );
}

#[tokio::test]
async fn visitante_e_redirecionado_para_login() {
    let app = TestApp::novo().await;
    let r = app.get("/exportar.csv", None).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/login"));
}

#[tokio::test]
async fn cabecalhos_bom_e_formato_do_csv() {
    let app = TestApp::novo().await;
    let c = app.cadastrar_e_logar("Maria", SENHA).await;
    criar_ativo(&app, &c, "PETR4", "Acao", "40,00").await;
    criar_ativo(&app, &c, "SemValor", "Cripto", "").await;

    let r = app.get("/exportar.csv", Some(&c)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.headers[header::CONTENT_TYPE], "text/csv; charset=utf-8");
    assert_eq!(
        r.headers[header::CONTENT_DISPOSITION],
        "attachment; filename=\"rustyield-carteira.csv\""
    );
    assert!(r.corpo.starts_with('\u{FEFF}'), "sem BOM");
    let linhas: Vec<&str> = r.corpo.split("\r\n").collect();
    assert!(linhas[0].contains("Nome;Tipo;Quantidade;Preço médio"));
    assert_eq!(
        linhas[1],
        "PETR4;Acao;10;30,25;302,50;40,00;400,00;97,50;32,23;2024-01-10"
    );
    assert_eq!(linhas[2], "SemValor;Cripto;10;30,25;302,50;;;;;2024-01-10");
}

#[tokio::test]
async fn so_exporta_ativos_do_proprio_usuario() {
    let app = TestApp::novo().await;
    let ca = app.cadastrar_e_logar("UsuarioA", SENHA).await;
    let cb = app.cadastrar_e_logar("UsuarioB", SENHA).await;
    criar_ativo(&app, &ca, "SO-DO-A", "Acao", "40,00").await;
    criar_ativo(&app, &cb, "SO-DO-B", "Acao", "40,00").await;

    let ra = app.get("/exportar.csv", Some(&ca)).await;
    assert!(ra.corpo.contains("SO-DO-A") && !ra.corpo.contains("SO-DO-B"));
    let rb = app.get("/exportar.csv", Some(&cb)).await;
    assert!(rb.corpo.contains("SO-DO-B") && !rb.corpo.contains("SO-DO-A"));
}

#[tokio::test]
async fn respeita_filtro_ordem_e_ignora_parametros_invalidos() {
    let app = TestApp::novo().await;
    let c = app.cadastrar_e_logar("Maria", SENHA).await;
    criar_ativo(&app, &c, "Beta", "Acao", "40,00").await;
    criar_ativo(&app, &c, "alfa", "FII", "20,00").await;
    criar_ativo(&app, &c, "Gama", "Acao", "50,00").await;

    let r = app
        .get("/exportar.csv?tipo=Acao&ordem=valor_atual", Some(&c))
        .await;
    assert!(!r.corpo.contains("alfa"));
    assert!(r.corpo.find("Beta").unwrap() < r.corpo.find("Gama").unwrap());

    let r = app.get("/exportar.csv?tipo=XYZ&ordem=lixo", Some(&c)).await;
    assert_eq!(r.status, StatusCode::OK);
    let (a, b, g) = (
        r.corpo.find("alfa").unwrap(),
        r.corpo.find("Beta").unwrap(),
        r.corpo.find("Gama").unwrap(),
    );
    assert!(a < b && b < g, "ordem padrão por nome");
}

#[tokio::test]
async fn nome_com_formula_e_neutralizado() {
    let app = TestApp::novo().await;
    let c = app.cadastrar_e_logar("Maria", SENHA).await;
    criar_ativo(&app, &c, "=HYPERLINK(\"http://x\")", "Acao", "40,00").await;

    let r = app.get("/exportar.csv", Some(&c)).await;
    let linha = r.corpo.split("\r\n").nth(1).unwrap();
    assert!(
        linha.starts_with("\"'=HYPERLINK(\"\"http://x\"\")\";Acao;"),
        "{linha}"
    );
}

#[tokio::test]
async fn dashboard_tem_link_de_exportacao_com_tipo_e_ordem() {
    let app = TestApp::novo().await;
    let c = app.cadastrar_e_logar("Maria", SENHA).await;
    criar_ativo(&app, &c, "Beta", "Acao", "40,00").await;

    let r = app
        .get("/?tipo=Acao&ordem=resultado_percentual", Some(&c))
        .await;
    assert!(r.corpo.contains("Exportar CSV"));
    assert!(
        r.corpo
            .contains("/exportar.csv?tipo=Acao&#38;ordem=resultado_percentual")
            || r.corpo
                .contains("/exportar.csv?tipo=Acao&amp;ordem=resultado_percentual"),
        "{}",
        r.corpo
    );
}
