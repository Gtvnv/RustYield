//! Testes de integração de cadastro, login e logout (PostgreSQL real).
//!
//! **Validates: Requirements 12.3, 2.1, 2.2, 2.3, 2.4, 3.1, 3.2, 3.4, 3.5, 3.6**

mod common;

use axum::http::StatusCode;
use common::db::TestApp;

const SENHA: &str = "senha-segura-123";
const MSG_LOGIN_INVALIDO: &str = "Usuário ou senha inválidos";

async fn contar_usuarios(app: &TestApp) -> i64 {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM usuarios")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    n
}

#[tokio::test]
async fn cadastro_valido_redireciona_para_login_e_persiste_hash() {
    let app = TestApp::novo().await;
    let r = app
        .post_form(
            "/cadastro",
            &[
                ("nome_usuario", "Ana"),
                ("senha", SENHA),
                ("confirmacao_senha", SENHA),
            ],
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/login"));

    let (nome, hash): (String, String) =
        sqlx::query_as("SELECT nome_usuario, senha_hash FROM usuarios")
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(nome, "Ana");
    assert_ne!(hash, SENHA);
}

#[tokio::test]
async fn cadastro_com_nome_duplicado_sem_diferenciar_caixa_e_rejeitado() {
    let app = TestApp::novo().await;
    app.cadastrar_usuario("Ana", SENHA).await;

    let r = app
        .post_form(
            "/cadastro",
            &[
                ("nome_usuario", "ANA"),
                ("senha", SENHA),
                ("confirmacao_senha", SENHA),
            ],
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(
        r.corpo.contains("Nome de usuário já está em uso"),
        "{}",
        r.corpo
    );
    assert_eq!(contar_usuarios(&app).await, 1);
}

#[tokio::test]
async fn cadastro_com_senha_curta_e_rejeitado_e_nao_cria_usuario() {
    let app = TestApp::novo().await;
    let r = app
        .post_form(
            "/cadastro",
            &[
                ("nome_usuario", "Bia"),
                ("senha", "curta"),
                ("confirmacao_senha", "curta"),
            ],
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.corpo.contains("entre 8 e 128"), "{}", r.corpo);
    assert!(r.corpo.contains("value=\"Bia\""));
    assert_eq!(contar_usuarios(&app).await, 0);
}

#[tokio::test]
async fn login_correto_define_cookie_e_redireciona_para_dashboard() {
    let app = TestApp::novo().await;
    app.cadastrar_usuario("Ana", SENHA).await;

    // Nome informado com outra caixa também autentica.
    let r = app
        .post_form("/login", &[("nome_usuario", "ana"), ("senha", SENHA)], None)
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/"));
    let cookie = r.cookie("sessao").expect("cookie de sessão");

    let dash = app.get("/", Some(&cookie)).await;
    assert_eq!(dash.status, StatusCode::OK);
}

#[tokio::test]
async fn login_incorreto_mostra_mensagem_unica_sem_cookie() {
    let app = TestApp::novo().await;
    app.cadastrar_usuario("Ana", SENHA).await;

    let casos = [("Ana", "senha-errada-999"), ("naoexiste", SENHA), ("", "")];
    for (nome, senha) in casos {
        let r = app
            .post_form("/login", &[("nome_usuario", nome), ("senha", senha)], None)
            .await;
        assert_eq!(r.status, StatusCode::OK, "{nome}");
        assert!(r.cookie("sessao").is_none(), "{nome}");
        assert!(r.corpo.contains(MSG_LOGIN_INVALIDO), "{nome}: {}", r.corpo);
    }
}

#[tokio::test]
async fn logout_remove_o_cookie_e_redireciona_para_login() {
    let app = TestApp::novo().await;
    let cookie = app.cadastrar_e_logar("Ana", SENHA).await;

    let r = app.post_form("/logout", &[], Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/login"));

    let set = r
        .headers
        .get_all(axum::http::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(str::to_lowercase)
        .find(|s| s.starts_with("sessao="))
        .expect("Set-Cookie de remoção da sessão");
    assert!(
        set.starts_with("sessao=;") || set.contains("max-age=0"),
        "{set}"
    );
    assert!(r.cookie("sessao").is_none());
}

#[tokio::test]
async fn acesso_protegido_sem_sessao_redireciona_para_login() {
    let app = TestApp::novo().await;
    for uri in ["/", "/ativos/novo"] {
        let r = app.get(uri, None).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER, "{uri}");
        assert_eq!(r.location(), Some("/login"), "{uri}");
    }

    // Cookie adulterado também é tratado como visitante.
    let r = app.get("/", Some("sessao=token-invalido")).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location(), Some("/login"));
}
