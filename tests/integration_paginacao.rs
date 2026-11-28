//! Integração (PostgreSQL real): paginação do Dashboard.

mod common;

use axum::http::StatusCode;
use common::db::TestApp;
use rustyield::finance::{AVISO_PAGINA_FORA_DO_INTERVALO, AVISO_PAGINA_INVALIDA};

const SENHA: &str = "senha-segura-123";

/// Insere `n` ativos "Ativo 01".."Ativo NN" (R$ 10,00 investidos e atuais cada).
async fn semear(app: &TestApp, usuario: &str, n: i32) {
    sqlx::query(
        "INSERT INTO ativos (user_id, nome, tipo, quantidade, preco_medio, valor_atual, data_aquisicao) \
         SELECT u.id, 'Ativo ' || LPAD(g::text, 2, '0'), 'Acao', 1, 10, 10, CURRENT_DATE \
         FROM usuarios u, generate_series(1, $2) g WHERE u.nome_usuario = $1",
    )
    .bind(usuario)
    .bind(n)
    .execute(&app.pool)
    .await
    .unwrap();
}

fn contem_ativo(corpo: &str, i: u32) -> bool {
    corpo.contains(&format!("<td>Ativo {i:02}</td>"))
}

#[tokio::test]
async fn quarenta_e_cinco_ativos_geram_tres_paginas_com_totais_da_carteira_inteira() {
    let app = TestApp::novo().await;
    let cookie = app.cadastrar_e_logar("ana", SENHA).await;
    semear(&app, "ana", 45).await;

    let r = app.get("/", Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.corpo.contains("Página 1 de 3"));
    assert!((1..=20).all(|i| contem_ativo(&r.corpo, i)));
    assert!(!contem_ativo(&r.corpo, 21));
    assert!(!r.corpo.contains("Anterior"));
    assert!(r.corpo.contains("pagina=2"));
    // Cartões somam os 45 ativos (45 x R$ 10,00).
    assert!(r.corpo.contains("R$ 450,00"));
    assert!(r.corpo.contains("href=\"/exportar.csv?ordem=nome\""));

    let r = app.get("/?pagina=2&ordem=nome", Some(&cookie)).await;
    assert!(r.corpo.contains("Página 2 de 3"));
    assert!((21..=40).all(|i| contem_ativo(&r.corpo, i)));
    assert!(!contem_ativo(&r.corpo, 20) && !contem_ativo(&r.corpo, 41));
    assert!(r.corpo.contains("Anterior") && r.corpo.contains("Próxima"));
    assert!(r.corpo.contains("R$ 450,00"));

    let r = app.get("/?pagina=3", Some(&cookie)).await;
    assert!(r.corpo.contains("Página 3 de 3"));
    assert!((41..=45).all(|i| contem_ativo(&r.corpo, i)));
    assert!(!r.corpo.contains("Próxima"));
}

#[tokio::test]
async fn pagina_invalida_ou_fora_do_intervalo_exibe_aviso_e_pagina_valida() {
    let app = TestApp::novo().await;
    let cookie = app.cadastrar_e_logar("ana", SENHA).await;
    semear(&app, "ana", 45).await;

    let r = app.get("/?pagina=999", Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.corpo.contains(AVISO_PAGINA_FORA_DO_INTERVALO));
    assert!(r.corpo.contains("Página 3 de 3"));
    assert!(contem_ativo(&r.corpo, 45));

    for q in ["abc", "0", "-1"] {
        let r = app.get(&format!("/?pagina={q}"), Some(&cookie)).await;
        assert_eq!(r.status, StatusCode::OK);
        assert!(r.corpo.contains(AVISO_PAGINA_INVALIDA), "pagina={q}");
        assert!(r.corpo.contains("Página 1 de 3"));
        assert!(contem_ativo(&r.corpo, 1));
    }
}

#[tokio::test]
async fn ate_vinte_ativos_nao_mostram_controles_de_paginacao() {
    let app = TestApp::novo().await;
    let cookie = app.cadastrar_e_logar("ana", SENHA).await;
    semear(&app, "ana", 20).await;

    let r = app.get("/", Some(&cookie)).await;
    assert!(contem_ativo(&r.corpo, 20));
    assert!(!r.corpo.contains("Página 1 de"));
    assert!(!r.corpo.contains("class=\"paginacao\""));
}
