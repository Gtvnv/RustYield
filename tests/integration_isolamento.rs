//! Isolamento entre usuários (PostgreSQL real).
//!
//! Requisitos: 12.4, 4.8, 6.6, 7.5, 11.3, 11.4.

mod common;

use axum::http::StatusCode;
use common::db::{Resposta, TestApp};
use uuid::Uuid;

const SENHA: &str = "senha-segura-123";

#[derive(Debug, PartialEq, sqlx::FromRow)]
struct Linha {
    id: Uuid,
    user_id: Uuid,
    nome: String,
    tipo: String,
    quantidade: String,
    preco_medio: String,
    valor_atual: Option<String>,
    data_aquisicao: String,
    atualizado_em: String,
}

async fn estado_no_banco(app: &TestApp) -> Vec<Linha> {
    sqlx::query_as::<_, Linha>(
        "SELECT id, user_id, nome, tipo, quantidade::text AS quantidade, \
         preco_medio::text AS preco_medio, valor_atual::text AS valor_atual, \
         data_aquisicao::text AS data_aquisicao, atualizado_em::text AS atualizado_em \
         FROM ativos ORDER BY id",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap()
}

async fn id_do_ativo(app: &TestApp, usuario: &str, nome: &str) -> Uuid {
    let (id,): (Uuid,) = sqlx::query_as(
        "SELECT a.id FROM ativos a JOIN usuarios u ON u.id = a.user_id \
         WHERE a.nome = $1 AND u.nome_usuario = $2",
    )
    .bind(nome)
    .bind(usuario)
    .fetch_one(&app.pool)
    .await
    .unwrap_or_else(|_| panic!("ativo {nome} de {usuario} não encontrado"));
    id
}

fn corpo_edicao<'a>(csrf: &'a str, nome: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("csrf_token", csrf),
        ("nome", nome),
        ("tipo", "FII"),
        ("quantidade", "999"),
        ("preco_medio", "1.00"),
        ("valor_atual", "2.00"),
        ("data_aquisicao", "2020-02-02"),
    ]
}

fn assert_mesma_resposta(a: &Resposta, b: &Resposta, ctx: &str) {
    assert_eq!(
        a.status,
        StatusCode::NOT_FOUND,
        "{ctx}: status do ativo alheio"
    );
    assert_eq!(a.status, b.status, "{ctx}: status");
    assert_eq!(a.corpo, b.corpo, "{ctx}: corpo");
}

#[tokio::test]
async fn usuario_a_nao_lista_ativos_do_usuario_b() {
    let app = TestApp::novo().await;
    let ca = app.cadastrar_e_logar("UsuarioA", SENHA).await;
    let cb = app.cadastrar_e_logar("UsuarioB", SENHA).await;

    criar_ativo_de(&app, &ca, "ATIVO-SO-DO-A", "UsuarioA").await;
    let id_b = criar_ativo_de(&app, &cb, "ATIVO-SO-DO-B", "UsuarioB").await;

    let ra = app.get("/", Some(&ca)).await;
    assert_eq!(ra.status, StatusCode::OK);
    assert!(ra.corpo.contains("ATIVO-SO-DO-A"));
    assert!(!ra.corpo.contains("ATIVO-SO-DO-B"), "A enxergou ativo de B");
    assert!(
        !ra.corpo.contains(&id_b.to_string()),
        "A enxergou o id do ativo de B"
    );

    let rb = app.get("/", Some(&cb)).await;
    assert!(rb.corpo.contains("ATIVO-SO-DO-B"));
    assert!(!rb.corpo.contains("ATIVO-SO-DO-A"), "B enxergou ativo de A");
}

async fn criar_ativo_de(app: &TestApp, cookie: &str, nome: &str, usuario: &str) -> Uuid {
    let csrf = app.obter_csrf(cookie).await;
    let r = app
        .post_form(
            "/ativos",
            &[
                ("csrf_token", csrf.as_str()),
                ("nome", nome),
                ("tipo", "Acao"),
                ("quantidade", "10"),
                ("preco_medio", "30.25"),
                ("valor_atual", "40.00"),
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
    id_do_ativo(app, usuario, nome).await
}

#[tokio::test]
async fn usuario_a_nao_edita_nem_exclui_ativo_do_usuario_b() {
    let app = TestApp::novo().await;
    let ca = app.cadastrar_e_logar("UsuarioA", SENHA).await;
    let cb = app.cadastrar_e_logar("UsuarioB", SENHA).await;

    criar_ativo_de(&app, &ca, "ATIVO-SO-DO-A", "UsuarioA").await;
    let id_b = criar_ativo_de(&app, &cb, "ATIVO-SO-DO-B", "UsuarioB").await;
    let inexistente = Uuid::new_v4();

    let antes = estado_no_banco(&app).await;
    assert_eq!(antes.len(), 2);

    let csrf_a = app.obter_csrf(&ca).await;

    // Abrir formulário de edição.
    let alheio = app.get(&format!("/ativos/{id_b}/editar"), Some(&ca)).await;
    let nada = app
        .get(&format!("/ativos/{inexistente}/editar"), Some(&ca))
        .await;
    assert_mesma_resposta(&alheio, &nada, "GET editar");

    // Atualizar.
    let campos = corpo_edicao(&csrf_a, "HACKEADO");
    let alheio = app
        .post_form(&format!("/ativos/{id_b}"), &campos, Some(&ca))
        .await;
    let nada = app
        .post_form(&format!("/ativos/{inexistente}"), &campos, Some(&ca))
        .await;
    assert_mesma_resposta(&alheio, &nada, "POST atualizar");

    // Excluir.
    let campos = [("csrf_token", csrf_a.as_str())];
    let alheio = app
        .post_form(&format!("/ativos/{id_b}/excluir"), &campos, Some(&ca))
        .await;
    let nada = app
        .post_form(
            &format!("/ativos/{inexistente}/excluir"),
            &campos,
            Some(&ca),
        )
        .await;
    assert_mesma_resposta(&alheio, &nada, "POST excluir");

    // Dados de B (e de A) inalterados no banco.
    let depois = estado_no_banco(&app).await;
    assert_eq!(
        antes, depois,
        "o banco foi alterado por requisições de A sobre ativo de B"
    );
    let b = depois.iter().find(|l| l.id == id_b).unwrap();
    assert_eq!(b.nome, "ATIVO-SO-DO-B");
    assert_eq!(b.tipo, "Acao");

    // B ainda consegue operar sobre o próprio ativo.
    let r = app.get(&format!("/ativos/{id_b}/editar"), Some(&cb)).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn dois_usuarios_podem_usar_o_mesmo_nome_de_ativo() {
    let app = TestApp::novo().await;
    let ca = app.cadastrar_e_logar("UsuarioA", SENHA).await;
    let cb = app.cadastrar_e_logar("UsuarioB", SENHA).await;

    let id_a = criar_ativo_de(&app, &ca, "PETR4", "UsuarioA").await;
    // Mesmo nome (inclusive variando caixa) para outro usuário.
    let id_b = criar_ativo_de(&app, &cb, "petr4", "UsuarioB").await;
    assert_ne!(id_a, id_b);

    let (n,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM ativos WHERE nome_normalizado = 'petr4'")
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(n, 2);

    // Cada um enxerga apenas o próprio.
    let ra = app.get("/", Some(&ca)).await;
    assert!(ra.corpo.contains(&id_a.to_string()));
    assert!(!ra.corpo.contains(&id_b.to_string()));
    let rb = app.get("/", Some(&cb)).await;
    assert!(rb.corpo.contains(&id_b.to_string()));
    assert!(!rb.corpo.contains(&id_a.to_string()));

    // Duplicidade dentro do mesmo usuário continua sendo rejeitada.
    let csrf = app.obter_csrf(&ca).await;
    let r = app
        .post_form(
            "/ativos",
            &[
                ("csrf_token", csrf.as_str()),
                ("nome", "Petr4"),
                ("tipo", "Acao"),
                ("quantidade", "1"),
                ("preco_medio", "1.00"),
                ("valor_atual", ""),
                ("data_aquisicao", "2024-01-10"),
            ],
            Some(&ca),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM ativos")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(n, 2);
}

#[tokio::test]
async fn usuario_a_nao_edita_ativo_de_b_usando_nome_ja_existente_em_a() {
    // Garante que a checagem de propriedade vem antes da de duplicidade de nome.
    let app = TestApp::novo().await;
    let ca = app.cadastrar_e_logar("UsuarioA", SENHA).await;
    let cb = app.cadastrar_e_logar("UsuarioB", SENHA).await;
    criar_ativo_de(&app, &ca, "COMPARTILHADO", "UsuarioA").await;
    let id_b = criar_ativo_de(&app, &cb, "COMPARTILHADO", "UsuarioB").await;

    let antes = estado_no_banco(&app).await;
    let csrf_a = app.obter_csrf(&ca).await;
    let r = app
        .post_form(
            &format!("/ativos/{id_b}"),
            &corpo_edicao(&csrf_a, "COMPARTILHADO"),
            Some(&ca),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(antes, estado_no_banco(&app).await);
}
