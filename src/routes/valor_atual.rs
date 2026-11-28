//! Edição rápida do valor atual de um ativo.

use askama::Template;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
    Form, Router,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::middleware::{
    gerar_token_csrf, validar_token_csrf, SessaoUsuario, UsuarioAutenticado,
};
use crate::error::AppError;
use crate::models::{Ativo, AtivoValidado};
use crate::validation::ativo::validar_valor_atual;

const MSG_ATIVO_NAO_ENCONTRADO: &str = "Ativo não encontrado";
const MSG_FALHA_PERSISTENCIA: &str = "Não foi possível salvar o ativo. Tente novamente mais tarde.";

/// Rotas de edição rápida do valor atual (protegidas por `UsuarioAutenticado`).
pub fn router() -> Router<AppState> {
    Router::new().route("/ativos/{id}/valor-atual", get(formulario).post(salvar))
}

#[derive(Debug, Deserialize)]
struct ValorAtualForm {
    #[serde(default)]
    csrf_token: String,
    #[serde(default)]
    valor_atual: String,
}

#[derive(Template)]
#[template(path = "valor_atual.html")]
struct ValorAtualTemplate {
    id: Uuid,
    nome: String,
    csrf_token: String,
    valor_atual: String,
    erro_valor: Option<String>,
    erro_geral: Option<&'static str>,
}

fn renderizar(
    sessao: &SessaoUsuario,
    state: &AppState,
    ativo: &Ativo,
    valor_atual: String,
    erro_valor: Option<String>,
    erro_geral: Option<&'static str>,
) -> Result<String, AppError> {
    let csrf_token = gerar_token_csrf(&sessao.jwt, &state.config.jwt_secret)?;
    ValorAtualTemplate {
        id: ativo.id,
        nome: ativo.nome.clone(),
        csrf_token,
        valor_atual,
        erro_valor,
        erro_geral,
    }
    .render()
    .map_err(|e| AppError::Interno(format!("falha ao renderizar formulário: {e}")))
}

async fn formulario(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
    Path(id): Path<Uuid>,
) -> Result<Html<String>, AppError> {
    let ativo = state
        .repo
        .buscar_ativo(id, sessao.id)
        .await?
        .ok_or(AppError::NaoEncontrado(MSG_ATIVO_NAO_ENCONTRADO))?;
    let atual = ativo
        .valor_atual
        .map(|v| format!("{v:.2}"))
        .unwrap_or_default();
    renderizar(&sessao, &state, &ativo, atual, None, None).map(Html)
}

async fn salvar(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
    Path(id): Path<Uuid>,
    Form(form): Form<ValorAtualForm>,
) -> Result<Response, AppError> {
    validar_token_csrf(&sessao.jwt, &state.config.jwt_secret, &form.csrf_token)?;

    let ativo = state
        .repo
        .buscar_ativo(id, sessao.id)
        .await?
        .ok_or(AppError::NaoEncontrado(MSG_ATIVO_NAO_ENCONTRADO))?;

    let novo_valor = match validar_valor_atual(&form.valor_atual) {
        Ok(v) => v,
        Err(msg) => {
            let html = renderizar(&sessao, &state, &ativo, form.valor_atual, Some(msg), None)?;
            return Ok(Html(html).into_response());
        }
    };

    let dados = AtivoValidado {
        nome: ativo.nome.clone(),
        tipo: ativo.tipo,
        quantidade: ativo.quantidade,
        preco_medio: ativo.preco_medio,
        valor_atual: novo_valor,
        data_aquisicao: ativo.data_aquisicao,
    };
    match state.repo.atualizar_ativo(id, sessao.id, dados).await {
        Ok(_) => Ok(Redirect::to("/?sucesso=atualizado").into_response()),
        Err(e) => {
            tracing::error!(detalhe = %e, "falha de persistência ao atualizar valor atual");
            let html = renderizar(
                &sessao,
                &state,
                &ativo,
                form.valor_atual,
                None,
                Some(MSG_FALHA_PERSISTENCIA),
            )?;
            Ok((StatusCode::SERVICE_UNAVAILABLE, Html(html)).into_response())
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
        http::{header, Request},
    };
    use axum_extra::extract::cookie::SignedCookieJar;
    use chrono::Utc;
    use rust_decimal::Decimal;
    use tower::ServiceExt;

    use crate::auth::{emitir_jwt, middleware::criar_cookie_sessao};
    use crate::config::Config;
    use crate::models::{NovoAtivo, NovoUsuario, TipoAtivo, Usuario};
    use crate::repository::{RepoError, Repositorio};

    const SEGREDO: &str = "segredo-de-teste-com-tamanho-suficiente";

    #[derive(Default)]
    struct Fake {
        ativos: Mutex<Vec<Ativo>>,
        falhar: Mutex<bool>,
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
        async fn criar_ativo(&self, _: NovoAtivo) -> Result<Ativo, RepoError> {
            unimplemented!()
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
            if *self.falhar.lock().unwrap() {
                return Err(RepoError::Interno("banco fora".into()));
            }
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
        async fn excluir_ativo(&self, _: Uuid, _: Uuid) -> Result<bool, RepoError> {
            unimplemented!()
        }
        async fn nomes_ativos_do_usuario(&self, _: Uuid) -> Result<Vec<String>, RepoError> {
            unimplemented!()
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

    async fn chamar(c: &Ctx, metodo: &str, uri: &str, corpo: Option<String>) -> Response {
        let mut req = Request::builder()
            .method(metodo)
            .uri(uri)
            .header(header::COOKIE, &c.cookie);
        if corpo.is_some() {
            req = req.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        }
        router()
            .with_state(c.state.clone())
            .oneshot(req.body(Body::from(corpo.unwrap_or_default())).unwrap())
            .await
            .unwrap()
    }

    async fn texto(r: Response) -> String {
        String::from_utf8(to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap()
    }

    fn semear(c: &Ctx, user: Uuid, nome: &str, valor: Option<Decimal>) -> Ativo {
        let a = Ativo {
            id: Uuid::new_v4(),
            user_id: user,
            nome: nome.into(),
            tipo: TipoAtivo::Acao,
            quantidade: Decimal::new(105, 1),
            preco_medio: Decimal::TEN,
            valor_atual: valor,
            data_aquisicao: chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            criado_em: Utc::now(),
            atualizado_em: Utc::now(),
        };
        c.fake.ativos.lock().unwrap().push(a.clone());
        a
    }

    fn corpo(csrf: &str, valor: &str) -> String {
        format!("csrf_token={csrf}&valor_atual={valor}")
    }

    #[tokio::test]
    async fn formulario_mostra_nome_escapado_valor_e_csrf() {
        let c = ctx();
        let a = semear(&c, c.user, "<b>X</b>", Some(Decimal::new(1234, 2)));
        let r = chamar(&c, "GET", &format!("/ativos/{}/valor-atual", a.id), None).await;
        assert_eq!(r.status(), StatusCode::OK);
        let h = texto(r).await;
        assert!(!h.contains("<b>X</b>"));
        assert!(h.contains("value=\"12.34\""));
        assert!(h.contains(&format!("name=\"csrf_token\" value=\"{}\"", c.csrf)));
        assert!(h.contains(&format!("action=\"/ativos/{}/valor-atual\"", a.id)));
    }

    #[tokio::test]
    async fn atualiza_preservando_demais_campos_e_vazio_vira_indisponivel() {
        let c = ctx();
        let a = semear(&c, c.user, "VALE3", None);
        let uri = format!("/ativos/{}/valor-atual", a.id);
        let r = chamar(&c, "POST", &uri, Some(corpo(&c.csrf, "35%2C50"))).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(r.headers()[header::LOCATION], "/?sucesso=atualizado");
        {
            let v = c.fake.ativos.lock().unwrap();
            assert_eq!(v[0].valor_atual, Some(Decimal::new(3550, 2)));
            assert_eq!(v[0].nome, "VALE3");
            assert_eq!(v[0].quantidade, Decimal::new(105, 1));
            assert_eq!(v[0].preco_medio, Decimal::TEN);
            assert_eq!(v[0].data_aquisicao, a.data_aquisicao);
            assert_eq!(v[0].criado_em, a.criado_em);
        }
        let r = chamar(&c, "POST", &uri, Some(corpo(&c.csrf, ""))).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(c.fake.ativos.lock().unwrap()[0].valor_atual, None);
    }

    #[tokio::test]
    async fn valor_invalido_reexibe_erro_sem_alterar() {
        let c = ctx();
        let a = semear(&c, c.user, "VALE3", Some(Decimal::TEN));
        for ruim in ["abc", "0", "-1"] {
            let uri = format!("/ativos/{}/valor-atual", a.id);
            let r = chamar(&c, "POST", &uri, Some(corpo(&c.csrf, ruim))).await;
            assert_eq!(r.status(), StatusCode::OK, "{ruim}");
            let h = texto(r).await;
            assert!(h.contains("class=\"erro-campo\""), "{ruim}");
            assert!(h.contains(&format!("value=\"{ruim}\"")));
        }
        assert_eq!(
            c.fake.ativos.lock().unwrap()[0].valor_atual,
            Some(Decimal::TEN)
        );
    }

    #[tokio::test]
    async fn csrf_invalido_retorna_403_antes_de_qualquer_alteracao() {
        let c = ctx();
        let a = semear(&c, c.user, "VALE3", Some(Decimal::TEN));
        let uri = format!("/ativos/{}/valor-atual", a.id);
        let r = chamar(&c, "POST", &uri, Some(corpo("errado", "99"))).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        let r = chamar(&c, "POST", &uri, Some("valor_atual=99".into())).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            c.fake.ativos.lock().unwrap()[0].valor_atual,
            Some(Decimal::TEN)
        );
    }

    #[tokio::test]
    async fn alheio_e_inexistente_retornam_o_mesmo_404() {
        let c = ctx();
        let alheio = semear(&c, Uuid::new_v4(), "ALHEIO", Some(Decimal::TEN));
        let mut corpos = Vec::new();
        for id in [alheio.id, Uuid::new_v4()] {
            let uri = format!("/ativos/{id}/valor-atual");
            let r = chamar(&c, "GET", &uri, None).await;
            assert_eq!(r.status(), StatusCode::NOT_FOUND);
            corpos.push(texto(r).await);
            let r = chamar(&c, "POST", &uri, Some(corpo(&c.csrf, "99"))).await;
            assert_eq!(r.status(), StatusCode::NOT_FOUND);
        }
        assert_eq!(corpos[0], corpos[1]);
        assert_eq!(
            c.fake.ativos.lock().unwrap()[0].valor_atual,
            Some(Decimal::TEN)
        );
    }

    #[tokio::test]
    async fn falha_de_persistencia_mostra_mensagem_geral() {
        let c = ctx();
        let a = semear(&c, c.user, "VALE3", None);
        *c.fake.falhar.lock().unwrap() = true;
        let uri = format!("/ativos/{}/valor-atual", a.id);
        let r = chamar(&c, "POST", &uri, Some(corpo(&c.csrf, "5"))).await;
        assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
        let h = texto(r).await;
        assert!(h.contains(MSG_FALHA_PERSISTENCIA));
        assert!(!h.contains("banco fora"));
    }
}
