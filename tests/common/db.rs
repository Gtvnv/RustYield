//! Infraestrutura de testes de integração com PostgreSQL real.
//!
//! - Lê `TEST_DATABASE_URL` (fallback: `DATABASE_URL`).
//! - Aplica as migrações, limpa as tabelas e monta o router da aplicação.
//! - Serializa os testes que compartilham o banco com um `pg_advisory_lock` de sessão,
//!   mantido por uma conexão dedicada enquanto o `TestApp` viver. Vale entre threads e
//!   entre processos (execuções simultâneas de `cargo test` no mesmo banco).
//!   Ao descartar o `TestApp` a conexão fecha e o servidor libera o lock.
//! - Falha de conexão ou de configuração faz o teste dar panic (sem skip silencioso).
#![allow(dead_code)]

use std::sync::Arc;

use axum::{
    body::{to_bytes, Body},
    http::{header, Request, Response, StatusCode},
    Router,
};
use sqlx::{Connection, PgConnection, PgPool};
use tower::ServiceExt;

use rustyield::app::{criar_router, AppState};
use rustyield::config::Config;
use rustyield::repository::{criar_pool, executar_migracoes, RepositorioPg};

/// Segredo usado nos testes de integração.
pub const JWT_SECRET_TESTE: &str = "segredo-de-teste-de-integracao-com-tamanho-suficiente";

/// Chave do advisory lock que serializa o uso do banco de testes.
const CHAVE_LOCK_BANCO: i64 = 0x5255_5354_5949_4C44;

/// URL do banco de testes: `TEST_DATABASE_URL`, com fallback para `DATABASE_URL`.
pub fn url_banco_teste() -> String {
    std::env::var("TEST_DATABASE_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            std::env::var("DATABASE_URL")
                .ok()
                .filter(|v| !v.trim().is_empty())
        })
        .expect("defina TEST_DATABASE_URL (ou DATABASE_URL) para os testes de integração")
}

/// Resposta já com o corpo lido.
#[derive(Debug)]
pub struct Resposta {
    pub status: StatusCode,
    pub headers: header::HeaderMap,
    pub corpo: String,
}

impl Resposta {
    /// Valor do cabeçalho `Location`, se houver.
    pub fn location(&self) -> Option<&str> {
        self.headers
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
    }

    /// Primeiro `Set-Cookie` com o nome dado e valor não vazio, no formato `nome=valor`.
    pub fn cookie(&self, nome: &str) -> Option<String> {
        let prefixo = format!("{nome}=");
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .map(|s| s.split(';').next().unwrap_or("").trim().to_string())
            .find(|c| c.starts_with(&prefixo) && c.len() > prefixo.len())
    }
}

/// Ambiente de teste: banco limpo + router. Mantém o lock global enquanto viver.
pub struct TestApp {
    pub pool: PgPool,
    pub router: Router,
    /// Conexão dedicada que segura o advisory lock de sessão; fechá-la libera o lock.
    _conexao_lock: PgConnection,
}

impl TestApp {
    /// Conecta, migra, limpa as tabelas e monta o router.
    pub async fn novo() -> Self {
        let url = url_banco_teste();
        let mut conexao_lock = PgConnection::connect(&url)
            .await
            .unwrap_or_else(|e| panic!("falha ao conectar para o lock do banco de testes: {e}"));
        sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(CHAVE_LOCK_BANCO)
            .execute(&mut conexao_lock)
            .await
            .unwrap_or_else(|e| panic!("falha ao obter o advisory lock: {e}"));
        let pool = criar_pool(&url)
            .await
            .unwrap_or_else(|e| panic!("falha ao conectar ao banco de testes: {e}"));
        executar_migracoes(&pool)
            .await
            .unwrap_or_else(|e| panic!("falha ao executar migrações: {e}"));
        sqlx::query("TRUNCATE ativos, usuarios RESTART IDENTITY CASCADE")
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("falha ao limpar tabelas: {e}"));

        let config = Config {
            database_url: url,
            jwt_secret: JWT_SECRET_TESTE.to_string(),
            port: 8080,
            cookie_secure: false,
        };
        let repo = Arc::new(RepositorioPg::new(pool.clone()));
        let router = criar_router(AppState::new(repo, config));
        Self {
            pool,
            router,
            _conexao_lock: conexao_lock,
        }
    }

    /// Envia uma requisição ao router (`oneshot`) e lê o corpo.
    pub async fn enviar(&self, req: Request<Body>) -> Resposta {
        let r: Response<Body> = self
            .router
            .clone()
            .oneshot(req)
            .await
            .expect("router falhou");
        let (partes, corpo) = r.into_parts();
        let bytes = to_bytes(corpo, usize::MAX).await.expect("corpo ilegível");
        Resposta {
            status: partes.status,
            headers: partes.headers,
            corpo: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    /// GET opcionalmente com cookie (`nome=valor`).
    pub async fn get(&self, uri: &str, cookie: Option<&str>) -> Resposta {
        let mut b = Request::builder().method("GET").uri(uri);
        if let Some(c) = cookie {
            b = b.header(header::COOKIE, c);
        }
        self.enviar(b.body(Body::empty()).unwrap()).await
    }

    /// POST `application/x-www-form-urlencoded` opcionalmente com cookie.
    /// `campos` são codificados como percent-encoding.
    pub async fn post_form(
        &self,
        uri: &str,
        campos: &[(&str, &str)],
        cookie: Option<&str>,
    ) -> Resposta {
        self.post_form_bruto(uri, &codificar_form(campos), cookie)
            .await
    }

    /// POST com corpo de formulário já codificado.
    pub async fn post_form_bruto(&self, uri: &str, corpo: &str, cookie: Option<&str>) -> Resposta {
        let mut b = Request::builder()
            .method("POST")
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(c) = cookie {
            b = b.header(header::COOKIE, c);
        }
        self.enviar(b.body(Body::from(corpo.to_owned())).unwrap())
            .await
    }

    /// Cadastra um usuário (senha e confirmação iguais); exige o redirecionamento para /login.
    pub async fn cadastrar_usuario(&self, nome: &str, senha: &str) {
        let r = self
            .post_form(
                "/cadastro",
                &[
                    ("nome_usuario", nome),
                    ("senha", senha),
                    ("confirmacao_senha", senha),
                ],
                None,
            )
            .await;
        assert_eq!(
            r.status,
            StatusCode::SEE_OTHER,
            "cadastro falhou: {}",
            r.corpo
        );
        assert_eq!(r.location(), Some("/login"));
    }

    /// Faz login e devolve o cookie de sessão (`sessao=...`) pronto para o cabeçalho `Cookie`.
    pub async fn login(&self, nome: &str, senha: &str) -> String {
        let r = self
            .post_form("/login", &[("nome_usuario", nome), ("senha", senha)], None)
            .await;
        assert_eq!(r.status, StatusCode::SEE_OTHER, "login falhou: {}", r.corpo);
        r.cookie("sessao").expect("login sem cookie de sessão")
    }

    /// Cadastra e autentica; devolve o cookie de sessão.
    pub async fn cadastrar_e_logar(&self, nome: &str, senha: &str) -> String {
        self.cadastrar_usuario(nome, senha).await;
        self.login(nome, senha).await
    }

    /// Abre `/ativos/novo` com a sessão e extrai o token CSRF.
    pub async fn obter_csrf(&self, cookie: &str) -> String {
        let r = self.get("/ativos/novo", Some(cookie)).await;
        assert_eq!(
            r.status,
            StatusCode::OK,
            "GET /ativos/novo falhou: {}",
            r.corpo
        );
        extrair_csrf(&r.corpo).expect("campo csrf_token não encontrado no HTML")
    }
}

/// Extrai o valor do campo oculto `csrf_token` do HTML.
pub fn extrair_csrf(html: &str) -> Option<String> {
    let pos = html.find("name=\"csrf_token\"")?;
    let resto = &html[pos..];
    let fim_tag = resto.find('>')?;
    let tag = &resto[..fim_tag];
    let ini = tag.find("value=\"")? + "value=\"".len();
    let fim = tag[ini..].find('"')?;
    Some(tag[ini..ini + fim].to_string())
}

/// Codifica pares chave/valor como `application/x-www-form-urlencoded`.
pub fn codificar_form(campos: &[(&str, &str)]) -> String {
    campos
        .iter()
        .map(|(k, v)| format!("{}={}", pct(k), pct(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn pct(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
