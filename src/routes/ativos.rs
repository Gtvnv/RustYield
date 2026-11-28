//! Criar, editar e excluir ativo (formulário e rotas protegidas).

use askama::Template;
use axum::{
    extract::{Path, State},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Form, Router,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::middleware::gerar_token_csrf;
use crate::auth::middleware::{validar_token_csrf, SessaoUsuario, UsuarioAutenticado};
use crate::error::{AppError, ErrosValidacao};
use crate::models::{Ativo, AtivoFormInput, TipoAtivo};
use crate::repository::RepoError;
use crate::validation::ativo::{validar_ativo, NomeAtivoExistente, MSG_NOME_DUPLICADO};

const MSG_ATIVO_NAO_ENCONTRADO: &str = "Ativo não encontrado";
const MSG_FALHA_PERSISTENCIA: &str = "Não foi possível salvar o ativo. Tente novamente mais tarde.";

/// Rotas de ativos (todas protegidas por `UsuarioAutenticado`).
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/ativos/novo", get(novo))
        .route("/ativos", post(criar))
        .route("/ativos/{id}/editar", get(editar))
        .route("/ativos/{id}", post(atualizar))
        .route(
            "/ativos/{id}/excluir",
            get(confirmar_exclusao).post(excluir),
        )
}

/// Formulário recebido: campos do ativo + token CSRF.
#[derive(Debug, Default, Deserialize)]
struct AtivoForm {
    #[serde(default)]
    csrf_token: String,
    #[serde(default)]
    nome: String,
    #[serde(default)]
    tipo: String,
    #[serde(default)]
    quantidade: String,
    #[serde(default)]
    preco_medio: String,
    #[serde(default)]
    valor_atual: String,
    #[serde(default)]
    data_aquisicao: String,
}

impl AtivoForm {
    fn separar(self) -> (String, AtivoFormInput) {
        (
            self.csrf_token,
            AtivoFormInput {
                nome: self.nome,
                tipo: self.tipo,
                quantidade: self.quantidade,
                preco_medio: self.preco_medio,
                valor_atual: self.valor_atual,
                data_aquisicao: self.data_aquisicao,
            },
        )
    }
}

#[derive(Debug, Deserialize)]
struct CsrfForm {
    #[serde(default)]
    csrf_token: String,
}

struct TipoOpcao {
    valor: &'static str,
    selecionado: bool,
}

#[derive(Default)]
struct ErrosCampos {
    nome: Option<String>,
    tipo: Option<String>,
    quantidade: Option<String>,
    preco_medio: Option<String>,
    valor_atual: Option<String>,
    data_aquisicao: Option<String>,
}

impl From<&ErrosValidacao> for ErrosCampos {
    fn from(e: &ErrosValidacao) -> Self {
        let m = |c: &str| e.mensagem_do_campo(c).map(str::to_string);
        Self {
            nome: m("nome"),
            tipo: m("tipo"),
            quantidade: m("quantidade"),
            preco_medio: m("preco_medio"),
            valor_atual: m("valor_atual"),
            data_aquisicao: m("data_aquisicao"),
        }
    }
}

#[derive(Template)]
#[template(path = "ativo_form.html")]
struct FormTemplate {
    titulo: &'static str,
    acao: String,
    csrf_token: String,
    valores: AtivoFormInput,
    erros: ErrosCampos,
    erro_geral: Option<&'static str>,
    tipos: Vec<TipoOpcao>,
    tipo_vazio: bool,
}

fn renderizar(
    sessao: &SessaoUsuario,
    state: &AppState,
    titulo: &'static str,
    acao: String,
    valores: AtivoFormInput,
    erros: ErrosCampos,
    erro_geral: Option<&'static str>,
) -> Result<String, AppError> {
    let csrf_token = gerar_token_csrf(&sessao.jwt, &state.config.jwt_secret)?;
    let escolhido = valores.tipo.trim().parse::<TipoAtivo>().ok();
    let tipos = TipoAtivo::todos()
        .iter()
        .map(|t| TipoOpcao {
            valor: t.como_texto(),
            selecionado: escolhido == Some(*t),
        })
        .collect();
    FormTemplate {
        titulo,
        acao,
        csrf_token,
        tipo_vazio: escolhido.is_none(),
        valores,
        erros,
        erro_geral,
        tipos,
    }
    .render()
    .map_err(|e| AppError::Interno(format!("falha ao renderizar formulário: {e}")))
}

fn valores_do_ativo(a: &Ativo) -> AtivoFormInput {
    AtivoFormInput {
        nome: a.nome.clone(),
        tipo: a.tipo.como_texto().to_string(),
        quantidade: a.quantidade.normalize().to_string(),
        preco_medio: format!("{:.2}", a.preco_medio),
        valor_atual: a.valor_atual.map(|v| format!("{v:.2}")).unwrap_or_default(),
        data_aquisicao: a.data_aquisicao.format("%Y-%m-%d").to_string(),
    }
}

fn csrf_ok(sessao: &SessaoUsuario, state: &AppState, token: &str) -> Result<(), AppError> {
    validar_token_csrf(&sessao.jwt, &state.config.jwt_secret, token)
}

fn existentes(ativos: &[Ativo]) -> Vec<NomeAtivoExistente> {
    ativos
        .iter()
        .map(|a| NomeAtivoExistente {
            id: a.id,
            nome: a.nome.clone(),
        })
        .collect()
}

async fn novo(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
) -> Result<Html<String>, AppError> {
    renderizar(
        &sessao,
        &state,
        "Novo ativo",
        "/ativos".into(),
        AtivoFormInput::default(),
        ErrosCampos::default(),
        None,
    )
    .map(Html)
}

async fn criar(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
    Form(form): Form<AtivoForm>,
) -> Result<Response, AppError> {
    let (token, input) = form.separar();
    csrf_ok(&sessao, &state, &token)?;

    let ativos = state.repo.listar_ativos_do_usuario(sessao.id).await?;
    let validado = match validar_ativo(&input, &existentes(&ativos), None) {
        Ok(v) => v,
        Err(erros) => {
            let html = renderizar(
                &sessao,
                &state,
                "Novo ativo",
                "/ativos".into(),
                input,
                (&erros).into(),
                None,
            )?;
            return Ok(Html(html).into_response());
        }
    };

    match state.repo.criar_ativo(validado.para_novo(sessao.id)).await {
        Ok(_) => Ok(Redirect::to("/?sucesso=criado").into_response()),
        Err(e) => {
            let (erros, geral) = erros_de_persistencia(&e);
            let html = renderizar(
                &sessao,
                &state,
                "Novo ativo",
                "/ativos".into(),
                input,
                erros,
                geral,
            )?;
            Ok((axum::http::StatusCode::SERVICE_UNAVAILABLE, Html(html)).into_response())
        }
    }
}

/// Converte falha de persistência em erro de campo (nome duplicado) ou mensagem geral.
fn erros_de_persistencia(e: &RepoError) -> (ErrosCampos, Option<&'static str>) {
    match e {
        RepoError::NomeAtivoDuplicado => (
            ErrosCampos {
                nome: Some(MSG_NOME_DUPLICADO.to_string()),
                ..Default::default()
            },
            None,
        ),
        outro => {
            tracing::error!(detalhe = %outro, "falha de persistência ao salvar ativo");
            (ErrosCampos::default(), Some(MSG_FALHA_PERSISTENCIA))
        }
    }
}

async fn editar(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
    Path(id): Path<Uuid>,
) -> Result<Html<String>, AppError> {
    let ativo = state
        .repo
        .buscar_ativo(id, sessao.id)
        .await?
        .ok_or(AppError::NaoEncontrado(MSG_ATIVO_NAO_ENCONTRADO))?;
    renderizar(
        &sessao,
        &state,
        "Editar ativo",
        format!("/ativos/{id}"),
        valores_do_ativo(&ativo),
        ErrosCampos::default(),
        None,
    )
    .map(Html)
}

async fn atualizar(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
    Path(id): Path<Uuid>,
    Form(form): Form<AtivoForm>,
) -> Result<Response, AppError> {
    let (token, input) = form.separar();
    csrf_ok(&sessao, &state, &token)?;

    state
        .repo
        .buscar_ativo(id, sessao.id)
        .await?
        .ok_or(AppError::NaoEncontrado(MSG_ATIVO_NAO_ENCONTRADO))?;

    let acao = format!("/ativos/{id}");
    let ativos = state.repo.listar_ativos_do_usuario(sessao.id).await?;
    let validado = match validar_ativo(&input, &existentes(&ativos), Some(id)) {
        Ok(v) => v,
        Err(erros) => {
            let html = renderizar(
                &sessao,
                &state,
                "Editar ativo",
                acao,
                input,
                (&erros).into(),
                None,
            )?;
            return Ok(Html(html).into_response());
        }
    };

    match state.repo.atualizar_ativo(id, sessao.id, validado).await {
        Ok(_) => Ok(Redirect::to("/?sucesso=atualizado").into_response()),
        Err(e) => {
            let (erros, geral) = erros_de_persistencia(&e);
            let html = renderizar(&sessao, &state, "Editar ativo", acao, input, erros, geral)?;
            Ok((axum::http::StatusCode::SERVICE_UNAVAILABLE, Html(html)).into_response())
        }
    }
}

#[derive(Template)]
#[template(path = "ativo_excluir.html")]
struct ExcluirTemplate {
    id: Uuid,
    nome: String,
    csrf_token: String,
}

/// Página de confirmação de exclusão (funciona sem JavaScript).
async fn confirmar_exclusao(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
    Path(id): Path<Uuid>,
) -> Result<Html<String>, AppError> {
    let ativo = state
        .repo
        .buscar_ativo(id, sessao.id)
        .await?
        .ok_or(AppError::NaoEncontrado(MSG_ATIVO_NAO_ENCONTRADO))?;
    let csrf_token = gerar_token_csrf(&sessao.jwt, &state.config.jwt_secret)?;
    ExcluirTemplate {
        id,
        nome: ativo.nome,
        csrf_token,
    }
    .render()
    .map(Html)
    .map_err(|e| AppError::Interno(format!("falha ao renderizar confirmação: {e}")))
}

async fn excluir(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
    Path(id): Path<Uuid>,
    Form(form): Form<CsrfForm>,
) -> Result<Response, AppError> {
    csrf_ok(&sessao, &state, &form.csrf_token)?;

    match state.repo.excluir_ativo(id, sessao.id).await {
        Ok(true) => Ok(Redirect::to("/?sucesso=excluido").into_response()),
        Ok(false) => Err(AppError::NaoEncontrado(MSG_ATIVO_NAO_ENCONTRADO)),
        Err(e) => {
            tracing::error!(detalhe = %e, "falha de persistência ao excluir ativo");
            Ok(Redirect::to("/?erro=falha_persistencia").into_response())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use axum::{
        body::{to_bytes, Body},
        http::{header, Request, StatusCode},
    };
    use axum_extra::extract::cookie::SignedCookieJar;
    use chrono::Utc;
    use rust_decimal::Decimal;
    use tower::ServiceExt;

    use crate::auth::{emitir_jwt, middleware::criar_cookie_sessao};
    use crate::config::Config;
    use crate::models::{AtivoValidado, NovoAtivo, NovoUsuario, Usuario};
    use crate::repository::Repositorio;

    const SEGREDO: &str = "segredo-de-teste-com-tamanho-suficiente";

    #[derive(Default)]
    struct Fake {
        ativos: Mutex<Vec<Ativo>>,
        falhar: Mutex<bool>,
    }

    impl Fake {
        fn falha(&self) -> Result<(), RepoError> {
            if *self.falhar.lock().unwrap() {
                Err(RepoError::Interno("banco fora".into()))
            } else {
                Ok(())
            }
        }
    }

    #[async_trait]
    impl Repositorio for Fake {
        async fn criar_usuario(&self, _: NovoUsuario) -> Result<Usuario, RepoError> {
            unimplemented!()
        }
        async fn buscar_usuario_por_nome(&self, _: &str) -> Result<Option<Usuario>, RepoError> {
            unimplemented!()
        }
        async fn buscar_usuario_por_id(&self, _: Uuid) -> Result<Option<Usuario>, RepoError> {
            unimplemented!()
        }
        async fn criar_ativo(&self, n: NovoAtivo) -> Result<Ativo, RepoError> {
            self.falha()?;
            let a = Ativo {
                id: Uuid::new_v4(),
                user_id: n.user_id,
                nome: n.nome,
                tipo: n.tipo,
                quantidade: n.quantidade,
                preco_medio: n.preco_medio,
                valor_atual: n.valor_atual,
                data_aquisicao: n.data_aquisicao,
                criado_em: Utc::now(),
                atualizado_em: Utc::now(),
            };
            self.ativos.lock().unwrap().push(a.clone());
            Ok(a)
        }
        async fn listar_ativos_do_usuario(&self, u: Uuid) -> Result<Vec<Ativo>, RepoError> {
            Ok(self
                .ativos
                .lock()
                .unwrap()
                .iter()
                .filter(|a| a.user_id == u)
                .cloned()
                .collect())
        }
        async fn buscar_ativo(&self, id: Uuid, u: Uuid) -> Result<Option<Ativo>, RepoError> {
            Ok(self
                .ativos
                .lock()
                .unwrap()
                .iter()
                .find(|a| a.id == id && a.user_id == u)
                .cloned())
        }
        async fn atualizar_ativo(
            &self,
            id: Uuid,
            u: Uuid,
            d: AtivoValidado,
        ) -> Result<Ativo, RepoError> {
            self.falha()?;
            let mut v = self.ativos.lock().unwrap();
            let a = v
                .iter_mut()
                .find(|a| a.id == id && a.user_id == u)
                .ok_or_else(|| RepoError::Interno("inexistente".into()))?;
            a.nome = d.nome;
            a.tipo = d.tipo;
            a.quantidade = d.quantidade;
            a.preco_medio = d.preco_medio;
            a.valor_atual = d.valor_atual;
            a.data_aquisicao = d.data_aquisicao;
            Ok(a.clone())
        }
        async fn excluir_ativo(&self, id: Uuid, u: Uuid) -> Result<bool, RepoError> {
            self.falha()?;
            let mut v = self.ativos.lock().unwrap();
            let antes = v.len();
            v.retain(|a| !(a.id == id && a.user_id == u));
            Ok(v.len() != antes)
        }
        async fn nomes_ativos_do_usuario(&self, u: Uuid) -> Result<Vec<String>, RepoError> {
            Ok(self
                .listar_ativos_do_usuario(u)
                .await?
                .into_iter()
                .map(|a| a.nome)
                .collect())
        }
    }

    struct Ctx {
        fake: Arc<Fake>,
        state: AppState,
        user: Uuid,
        cookie: String,
        csrf: String,
    }

    fn ctx() -> Ctx {
        let fake = Arc::new(Fake::default());
        let state = AppState::new(
            fake.clone(),
            Config {
                database_url: "x".into(),
                jwt_secret: SEGREDO.into(),
                port: 80,
                cookie_secure: false,
            },
        );
        let user = Uuid::new_v4();
        let jwt = emitir_jwt(user, SEGREDO).unwrap();
        let resp = SignedCookieJar::new(state.key.clone())
            .add(criar_cookie_sessao(&jwt, false))
            .into_response();
        let cookie = resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let csrf = gerar_token_csrf(&jwt, SEGREDO).unwrap();
        Ctx {
            fake,
            state,
            user,
            cookie,
            csrf,
        }
    }

    async fn chamar(
        c: &Ctx,
        metodo: &str,
        uri: &str,
        corpo: Option<String>,
        logado: bool,
    ) -> Response {
        let mut req = Request::builder().method(metodo).uri(uri);
        if logado {
            req = req.header(header::COOKIE, &c.cookie);
        }
        if corpo.is_some() {
            req = req.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        }
        let app = router().with_state(c.state.clone());
        app.oneshot(req.body(Body::from(corpo.unwrap_or_default())).unwrap())
            .await
            .unwrap()
    }

    async fn texto(r: Response) -> String {
        String::from_utf8(to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap()
    }

    fn destino(r: &Response) -> &str {
        r.headers().get(header::LOCATION).unwrap().to_str().unwrap()
    }

    fn corpo_form(csrf: &str, nome: &str) -> String {
        format!(
            "csrf_token={csrf}&nome={nome}&tipo=Acao&quantidade=10%2C5&preco_medio=30.25\
             &valor_atual=&data_aquisicao=2024-01-10"
        )
    }

    fn semear(c: &Ctx, user: Uuid, nome: &str) -> Ativo {
        let a = Ativo {
            id: Uuid::new_v4(),
            user_id: user,
            nome: nome.into(),
            tipo: TipoAtivo::Acao,
            quantidade: Decimal::ONE,
            preco_medio: Decimal::TEN,
            valor_atual: None,
            data_aquisicao: chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            criado_em: Utc::now(),
            atualizado_em: Utc::now(),
        };
        c.fake.ativos.lock().unwrap().push(a.clone());
        a
    }

    #[tokio::test]
    async fn visitante_e_redirecionado_ao_login() {
        let c = ctx();
        let r = chamar(&c, "GET", "/ativos/novo", None, false).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(destino(&r), "/login");
    }

    #[tokio::test]
    async fn formulario_novo_tem_csrf_tipos_e_campos() {
        let c = ctx();
        let r = chamar(&c, "GET", "/ativos/novo", None, true).await;
        assert_eq!(r.status(), StatusCode::OK);
        let h = texto(r).await;
        assert!(h.contains(&format!("name=\"csrf_token\" value=\"{}\"", c.csrf)));
        for t in TipoAtivo::TODOS {
            assert!(h.contains(&format!("<option value=\"{}\"", t.como_texto())));
        }
        for campo in [
            "nome",
            "quantidade",
            "preco_medio",
            "valor_atual",
            "data_aquisicao",
        ] {
            assert!(h.contains(&format!("name=\"{campo}\"")));
        }
    }

    #[tokio::test]
    async fn criar_valido_associa_ao_usuario_e_redireciona() {
        let c = ctx();
        let r = chamar(
            &c,
            "POST",
            "/ativos",
            Some(corpo_form(&c.csrf, "PETR4")),
            true,
        )
        .await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(destino(&r), "/?sucesso=criado");
        let v = c.fake.ativos.lock().unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].user_id, c.user);
        assert_eq!(v[0].quantidade, Decimal::new(105, 1));
    }

    #[tokio::test]
    async fn csrf_invalido_retorna_403_sem_alterar() {
        let c = ctx();
        let a = semear(&c, c.user, "VALE3");
        for (m, u) in [
            ("POST", "/ativos".to_string()),
            ("POST", format!("/ativos/{}", a.id)),
            ("POST", format!("/ativos/{}/excluir", a.id)),
        ] {
            let r = chamar(&c, m, &u, Some(corpo_form("errado", "Outro")), true).await;
            assert_eq!(r.status(), StatusCode::FORBIDDEN, "{u}");
        }
        let v = c.fake.ativos.lock().unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].nome, "VALE3");
    }

    #[tokio::test]
    async fn invalido_reexibe_todos_erros_e_preserva_valores() {
        let c = ctx();
        let corpo = format!(
            "csrf_token={}&nome=&tipo=X&quantidade=abc&preco_medio=0&valor_atual=-1&data_aquisicao=",
            c.csrf
        );
        let r = chamar(&c, "POST", "/ativos", Some(corpo), true).await;
        assert_eq!(r.status(), StatusCode::OK);
        let h = texto(r).await;
        assert_eq!(h.matches("class=\"erro-campo\"").count(), 6);
        assert!(h.contains("value=\"abc\""));
        assert!(c.fake.ativos.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn nome_duplicado_vira_erro_no_campo_nome() {
        let c = ctx();
        semear(&c, c.user, "PETR4");
        let r = chamar(
            &c,
            "POST",
            "/ativos",
            Some(corpo_form(&c.csrf, "petr4")),
            true,
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK);
        assert!(texto(r).await.contains(MSG_NOME_DUPLICADO));
    }

    #[tokio::test]
    async fn falha_de_persistencia_reexibe_com_mensagem_geral() {
        let c = ctx();
        *c.fake.falhar.lock().unwrap() = true;
        let r = chamar(
            &c,
            "POST",
            "/ativos",
            Some(corpo_form(&c.csrf, "PETR4")),
            true,
        )
        .await;
        assert_eq!(r.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
        let h = texto(r).await;
        assert!(h.contains(MSG_FALHA_PERSISTENCIA));
        assert!(h.contains("value=\"PETR4\""));
        assert!(!h.contains("banco fora"));
    }

    #[tokio::test]
    async fn editar_exibe_valores_e_atualiza() {
        let c = ctx();
        let a = semear(&c, c.user, "VALE3");
        let r = chamar(&c, "GET", &format!("/ativos/{}/editar", a.id), None, true).await;
        assert_eq!(r.status(), StatusCode::OK);
        let h = texto(r).await;
        assert!(h.contains("value=\"VALE3\""));
        assert!(h.contains("<option value=\"Acao\" selected>"));
        assert!(h.contains(&format!("action=\"/ativos/{}\"", a.id)));

        // Mantém o próprio nome (não é duplicidade) e altera outros campos.
        let r = chamar(
            &c,
            "POST",
            &format!("/ativos/{}", a.id),
            Some(corpo_form(&c.csrf, "VALE3")),
            true,
        )
        .await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(destino(&r), "/?sucesso=atualizado");
        assert_eq!(
            c.fake.ativos.lock().unwrap()[0].quantidade,
            Decimal::new(105, 1)
        );
    }

    #[tokio::test]
    async fn ativo_inexistente_ou_de_outro_usuario_retorna_404_igual() {
        let c = ctx();
        let alheio = semear(&c, Uuid::new_v4(), "ALHEIO");
        let inexistente = Uuid::new_v4();
        let mut corpos = Vec::new();
        for id in [alheio.id, inexistente] {
            let r = chamar(&c, "GET", &format!("/ativos/{id}/editar"), None, true).await;
            assert_eq!(r.status(), StatusCode::NOT_FOUND);
            corpos.push(texto(r).await);
            let r = chamar(
                &c,
                "POST",
                &format!("/ativos/{id}"),
                Some(corpo_form(&c.csrf, "X")),
                true,
            )
            .await;
            assert_eq!(r.status(), StatusCode::NOT_FOUND);
            let r = chamar(
                &c,
                "POST",
                &format!("/ativos/{id}/excluir"),
                Some(format!("csrf_token={}", c.csrf)),
                true,
            )
            .await;
            assert_eq!(r.status(), StatusCode::NOT_FOUND);
            assert!(texto(r).await.contains("Ativo não encontrado"));
        }
        assert_eq!(corpos[0], corpos[1]);
        assert_eq!(c.fake.ativos.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn confirmacao_de_exclusao_exibe_nome_escapado_e_formulario() {
        let c = ctx();
        let a = semear(&c, c.user, "<b>VALE3</b>");
        let r = chamar(&c, "GET", &format!("/ativos/{}/excluir", a.id), None, true).await;
        assert_eq!(r.status(), StatusCode::OK);
        let h = texto(r).await;
        assert!(!h.contains("<b>VALE3</b>"));
        assert!(h.contains("&#60;b&#62;VALE3") || h.contains("&lt;b&gt;VALE3"));
        assert!(h.contains(&format!("action=\"/ativos/{}/excluir\"", a.id)));
        assert!(h.contains(&format!("name=\"csrf_token\" value=\"{}\"", c.csrf)));
        assert!(h.contains("Cancelar"));
        assert_eq!(c.fake.ativos.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn confirmacao_de_exclusao_404_igual_para_inexistente_e_alheio() {
        let c = ctx();
        let alheio = semear(&c, Uuid::new_v4(), "ALHEIO");
        let mut corpos = Vec::new();
        for id in [alheio.id, Uuid::new_v4()] {
            let r = chamar(&c, "GET", &format!("/ativos/{id}/excluir"), None, true).await;
            assert_eq!(r.status(), StatusCode::NOT_FOUND);
            corpos.push(texto(r).await);
        }
        assert_eq!(corpos[0], corpos[1]);
        let r = chamar(
            &c,
            "GET",
            &format!("/ativos/{}/excluir", alheio.id),
            None,
            false,
        )
        .await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
    }

    #[tokio::test]
    async fn excluir_sucesso_e_falha() {
        let c = ctx();
        let a = semear(&c, c.user, "VALE3");
        let corpo = format!("csrf_token={}", c.csrf);
        *c.fake.falhar.lock().unwrap() = true;
        let r = chamar(
            &c,
            "POST",
            &format!("/ativos/{}/excluir", a.id),
            Some(corpo.clone()),
            true,
        )
        .await;
        assert_eq!(destino(&r), "/?erro=falha_persistencia");
        assert_eq!(c.fake.ativos.lock().unwrap().len(), 1);

        *c.fake.falhar.lock().unwrap() = false;
        let r = chamar(
            &c,
            "POST",
            &format!("/ativos/{}/excluir", a.id),
            Some(corpo),
            true,
        )
        .await;
        assert_eq!(destino(&r), "/?sucesso=excluido");
        assert!(c.fake.ativos.lock().unwrap().is_empty());
    }
}
