//! Dashboard, filtro e ordenação.

use askama::Template;
use axum::{
    extract::{Query, State},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
    Router,
};
use axum_extra::extract::cookie::SignedCookieJar;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::Deserialize;

use crate::app::AppState;
use crate::auth::middleware::{
    gerar_token_csrf, remover_cookie_sessao, UsuarioAutenticado, ROTA_LOGIN,
};
use crate::error::AppError;
use crate::finance::{
    calcular_resultados, calcular_resumo, filtrar_por_tipo, ordenar_ativos, paginar,
    parse_ordenacao, parse_pagina, parse_tipo, percentual_participacao, CriterioOrdenacao,
    TAMANHO_PAGINA,
};
use crate::models::{AtivoComResultado, TipoAtivo};
use crate::validation::money::formatar_monetario;

/// Sinal de menos tipográfico (U+2212) usado nos resultados negativos.
const MENOS: &str = "\u{2212}";

/// Rotas do dashboard.
pub fn router() -> Router<AppState> {
    Router::new().route("/", get(inicio))
}

/// Parâmetros de consulta aceitos pelo Dashboard.
#[derive(Debug, Default, Deserialize)]
pub struct DashboardParams {
    pub tipo: Option<String>,
    pub ordem: Option<String>,
    pub pagina: Option<String>,
    pub sucesso: Option<String>,
    pub erro: Option<String>,
}

/// Mensagem de sucesso para o valor conhecido de `sucesso`; desconhecidos são ignorados.
fn mensagem_sucesso(valor: Option<&str>) -> Option<&'static str> {
    match valor {
        Some("criado") => Some("Ativo criado com sucesso"),
        Some("atualizado") => Some("Ativo atualizado com sucesso"),
        Some("excluido") => Some("Ativo excluído com sucesso"),
        _ => None,
    }
}

/// Mensagem de erro para o valor conhecido de `erro`; desconhecidos são ignorados.
fn mensagem_erro(valor: Option<&str>) -> Option<&'static str> {
    match valor {
        Some("falha_persistencia") => {
            Some("Não foi possível salvar a alteração. Tente novamente mais tarde.")
        }
        _ => None,
    }
}

/// Retorna `(negativo, valor absoluto arredondado a 2 casas)`.
fn separar_sinal(valor: Decimal) -> (bool, Decimal) {
    let arred = valor.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    (arred.is_sign_negative() && !arred.is_zero(), arred.abs())
}

/// "12,34%" (2 casas, vírgula decimal), sem sinal.
fn formatar_percentual_abs(abs: Decimal) -> String {
    format!("{:.2}%", abs).replace('.', ",")
}

/// Resultado formatado com classe CSS e sinal explícito quando negativo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultadoFmt {
    pub texto: String,
    pub classe: &'static str,
}

fn classe_do_sinal(negativo: bool, abs: Decimal) -> &'static str {
    if negativo {
        "resultado-negativo"
    } else if abs.is_zero() {
        "resultado-neutro"
    } else {
        "resultado-positivo"
    }
}

fn resultado_monetario(valor: Decimal) -> ResultadoFmt {
    let (neg, abs) = separar_sinal(valor);
    let sinal = if neg { MENOS } else { "" };
    ResultadoFmt {
        texto: format!("{sinal}{}", formatar_monetario(abs)),
        classe: classe_do_sinal(neg, abs),
    }
}

fn resultado_percentual(valor: Option<Decimal>) -> ResultadoFmt {
    let (neg, abs) = separar_sinal(valor.unwrap_or(Decimal::ZERO));
    let sinal = if neg { MENOS } else { "" };
    ResultadoFmt {
        texto: format!("{sinal}{}", formatar_percentual_abs(abs)),
        classe: classe_do_sinal(neg, abs),
    }
}

fn formatar_quantidade(q: Decimal) -> String {
    q.normalize().to_string().replace('.', ",")
}

pub struct LinhaAtivo {
    pub id: String,
    pub nome: String,
    pub tipo: &'static str,
    pub quantidade: String,
    pub preco_medio: String,
    pub valor_unitario: Option<String>,
    pub valor_posicao: Option<String>,
    pub resultado: Option<ResultadoFmt>,
}

impl From<&AtivoComResultado> for LinhaAtivo {
    fn from(a: &AtivoComResultado) -> Self {
        LinhaAtivo {
            id: a.ativo.id.to_string(),
            nome: a.ativo.nome.clone(),
            tipo: a.ativo.tipo.como_texto(),
            quantidade: formatar_quantidade(a.ativo.quantidade),
            preco_medio: formatar_monetario(a.ativo.preco_medio),
            valor_unitario: a.ativo.valor_atual.map(formatar_monetario),
            valor_posicao: a.valor_atual_total.map(formatar_monetario),
            resultado: a
                .resultado_percentual
                .map(|p| resultado_percentual(Some(p))),
        }
    }
}

pub struct ItemDistribuicao {
    pub tipo: &'static str,
    pub total: String,
    pub percentual: String,
}

pub struct Opcao {
    pub valor: &'static str,
    pub rotulo: &'static str,
    pub selecionado: bool,
}

#[derive(Template)]
#[template(path = "dashboard.html")]
pub struct DashboardTemplate {
    pub nome_usuario: String,
    pub csrf_token: String,
    pub mensagem_sucesso: Option<&'static str>,
    pub mensagem_erro: Option<&'static str>,
    pub aviso_tipo: Option<&'static str>,
    pub aviso_ordenacao: Option<&'static str>,
    pub total_investido: String,
    pub total_atual: String,
    pub resultado_valor: ResultadoFmt,
    pub resultado_pct: ResultadoFmt,
    pub carteira_vazia: bool,
    /// Nomes dos ativos sem valor atual (valor total atual incompleto).
    pub ativos_sem_valor: Vec<String>,
    pub distribuicao: Vec<ItemDistribuicao>,
    pub ativos: Vec<LinhaAtivo>,
    pub tipos: Vec<Opcao>,
    pub ordens: Vec<Opcao>,
    /// Link de exportação CSV preservando o tipo e a ordem atuais.
    pub exportar_href: String,
    pub aviso_pagina: Option<&'static str>,
    pub pagina_atual: usize,
    pub total_paginas: usize,
    /// Links anterior/próxima (somente quando existir a página correspondente).
    pub href_anterior: Option<String>,
    pub href_proxima: Option<String>,
}

/// `/?...&pagina=N` com o tipo (se houver) e a ordem já validados.
fn href_pagina(tipo: Option<TipoAtivo>, criterio: CriterioOrdenacao, pagina: usize) -> String {
    match tipo {
        Some(t) => format!(
            "/?tipo={}&ordem={}&pagina={}",
            t.como_texto(),
            criterio.como_texto(),
            pagina
        ),
        None => format!("/?ordem={}&pagina={}", criterio.como_texto(), pagina),
    }
}

/// `/exportar.csv?...` com o tipo (se houver) e a ordem já validados.
fn href_exportar(tipo: Option<TipoAtivo>, criterio: CriterioOrdenacao) -> String {
    match tipo {
        Some(t) => format!(
            "/exportar.csv?tipo={}&ordem={}",
            t.como_texto(),
            criterio.como_texto()
        ),
        None => format!("/exportar.csv?ordem={}", criterio.como_texto()),
    }
}

fn opcoes_tipo(selecionado: Option<TipoAtivo>) -> Vec<Opcao> {
    TipoAtivo::TODOS
        .iter()
        .map(|t| Opcao {
            valor: t.como_texto(),
            rotulo: t.como_texto(),
            selecionado: selecionado == Some(*t),
        })
        .collect()
}

fn opcoes_ordem(criterio: CriterioOrdenacao) -> Vec<Opcao> {
    [
        (CriterioOrdenacao::Nome, "Nome"),
        (CriterioOrdenacao::ValorAtual, "Valor atual da posição"),
        (CriterioOrdenacao::ResultadoPercentual, "Resultado (%)"),
    ]
    .into_iter()
    .map(|(c, rotulo)| Opcao {
        valor: c.como_texto(),
        rotulo,
        selecionado: c == criterio,
    })
    .collect()
}

async fn inicio(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
    jar: SignedCookieJar,
    Query(params): Query<DashboardParams>,
) -> Result<Response, AppError> {
    let todos = state.repo.listar_ativos_do_usuario(sessao.id).await?;

    let nome_usuario = match state.repo.buscar_usuario_por_id(sessao.id).await {
        Ok(Some(u)) => u.nome_usuario,
        // Usuário removido: a sessão é tratada como visitante.
        Ok(None) => {
            return Ok((
                jar.remove(remover_cookie_sessao()),
                Redirect::to(ROTA_LOGIN),
            )
                .into_response());
        }
        Err(e) => {
            tracing::error!(detalhe = %e, "falha ao buscar o usuário do dashboard");
            "Usuário".to_string()
        }
    };

    let (tipo, aviso_tipo) = parse_tipo(params.tipo.as_deref());
    let (criterio, aviso_ordenacao) = parse_ordenacao(params.ordem.as_deref());

    // Cartões e distribuição refletem a carteira inteira, independente do filtro.
    let resumo = calcular_resumo(&todos);
    let ativos_sem_valor: Vec<String> = todos
        .iter()
        .filter(|a| resumo.ativos_sem_valor_atual.contains(&a.id))
        .map(|a| a.nome.clone())
        .collect();

    let distribuicao: Vec<ItemDistribuicao> = TipoAtivo::TODOS
        .iter()
        .filter(|t| todos.iter().any(|a| a.tipo == **t))
        .map(|t| {
            let total = resumo
                .totais_por_tipo
                .get(t)
                .copied()
                .unwrap_or(Decimal::ZERO);
            let pct = percentual_participacao(total, resumo.valor_total_atual);
            ItemDistribuicao {
                tipo: t.como_texto(),
                total: formatar_monetario(total),
                percentual: formatar_percentual_abs(
                    pct.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero),
                ),
            }
        })
        .collect();

    let carteira_vazia = todos.is_empty();
    let linhas = ordenar_ativos(calcular_resultados(filtrar_por_tipo(todos, tipo)), criterio);
    let (pagina_pedida, aviso_param) = parse_pagina(params.pagina.as_deref());
    let paginada = paginar(linhas, pagina_pedida, TAMANHO_PAGINA);
    let aviso_pagina = aviso_param.or(paginada.aviso);
    let pagina_atual = paginada.pagina;
    let total_paginas = paginada.total_paginas;
    let ativos: Vec<LinhaAtivo> = paginada.itens.iter().map(LinhaAtivo::from).collect();
    let href_anterior = (pagina_atual > 1).then(|| href_pagina(tipo, criterio, pagina_atual - 1));
    let href_proxima =
        (pagina_atual < total_paginas).then(|| href_pagina(tipo, criterio, pagina_atual + 1));

    let csrf_token = gerar_token_csrf(&sessao.jwt, &state.config.jwt_secret)?;

    let pagina = DashboardTemplate {
        nome_usuario,
        csrf_token,
        mensagem_sucesso: mensagem_sucesso(params.sucesso.as_deref()),
        mensagem_erro: mensagem_erro(params.erro.as_deref()),
        aviso_tipo,
        aviso_ordenacao,
        total_investido: formatar_monetario(resumo.valor_total_investido),
        total_atual: formatar_monetario(resumo.valor_total_atual),
        resultado_valor: resultado_monetario(resumo.resultado_absoluto),
        resultado_pct: resultado_percentual(resumo.resultado_percentual),
        carteira_vazia,
        ativos_sem_valor,
        distribuicao,
        ativos,
        tipos: opcoes_tipo(tipo),
        ordens: opcoes_ordem(criterio),
        exportar_href: href_exportar(tipo, criterio),
        aviso_pagina,
        pagina_atual,
        total_paginas,
        href_anterior,
        href_proxima,
    };

    let html = pagina
        .render()
        .map_err(|e| AppError::Interno(format!("falha ao renderizar o dashboard: {e}")))?;
    Ok(Html(html).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use async_trait::async_trait;
    use axum::{
        body::{to_bytes, Body},
        http::{header, Request, StatusCode},
    };
    use axum_extra::extract::cookie::SignedCookieJar;
    use chrono::{NaiveDate, Utc};
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::auth::{emitir_jwt, middleware::criar_cookie_sessao};
    use crate::config::Config;
    use crate::models::{Ativo, AtivoValidado, NovoAtivo, NovoUsuario, Usuario};
    use crate::repository::{RepoError, Repositorio};

    const SEGREDO: &str = "segredo-de-teste-com-tamanho-suficiente";

    struct Fake {
        usuario: Usuario,
        ativos: Vec<Ativo>,
    }

    #[async_trait]
    impl Repositorio for Fake {
        async fn criar_usuario(&self, _: NovoUsuario) -> Result<Usuario, RepoError> {
            unimplemented!()
        }
        async fn buscar_usuario_por_nome(&self, _: &str) -> Result<Option<Usuario>, RepoError> {
            unimplemented!()
        }
        async fn buscar_usuario_por_id(&self, id: Uuid) -> Result<Option<Usuario>, RepoError> {
            Ok((id == self.usuario.id).then(|| self.usuario.clone()))
        }
        async fn criar_ativo(&self, _: NovoAtivo) -> Result<Ativo, RepoError> {
            unimplemented!()
        }
        async fn listar_ativos_do_usuario(&self, u: Uuid) -> Result<Vec<Ativo>, RepoError> {
            Ok(self
                .ativos
                .iter()
                .filter(|a| a.user_id == u)
                .cloned()
                .collect())
        }
        async fn buscar_ativo(&self, _: Uuid, _: Uuid) -> Result<Option<Ativo>, RepoError> {
            unimplemented!()
        }
        async fn atualizar_ativo(
            &self,
            _: Uuid,
            _: Uuid,
            _: AtivoValidado,
        ) -> Result<Ativo, RepoError> {
            unimplemented!()
        }
        async fn excluir_ativo(&self, _: Uuid, _: Uuid) -> Result<bool, RepoError> {
            unimplemented!()
        }
        async fn nomes_ativos_do_usuario(&self, _: Uuid) -> Result<Vec<String>, RepoError> {
            unimplemented!()
        }
    }

    fn ativo(
        user: Uuid,
        nome: &str,
        tipo: TipoAtivo,
        qtd: i64,
        pm: i64,
        atual: Option<i64>,
    ) -> Ativo {
        Ativo {
            id: Uuid::new_v4(),
            user_id: user,
            nome: nome.into(),
            tipo,
            quantidade: Decimal::from(qtd),
            preco_medio: Decimal::from(pm),
            valor_atual: atual.map(Decimal::from),
            data_aquisicao: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            criado_em: Utc::now(),
            atualizado_em: Utc::now(),
        }
    }

    fn montar(ativos_de: impl Fn(Uuid) -> Vec<Ativo>) -> (Router, String) {
        let user = Uuid::new_v4();
        let outro = Uuid::new_v4();
        let mut ativos = ativos_de(user);
        ativos.push(ativo(outro, "DE-OUTRO", TipoAtivo::Acao, 1, 1, Some(1)));
        let fake = Fake {
            usuario: Usuario {
                id: user,
                nome_usuario: "maria".into(),
                senha_hash: "h".into(),
                criado_em: Utc::now(),
            },
            ativos,
        };
        let config = Config {
            database_url: "x".into(),
            jwt_secret: SEGREDO.into(),
            port: 80,
            cookie_secure: false,
        };
        let state = AppState::new(Arc::new(fake), config);
        let jwt = emitir_jwt(user, SEGREDO).unwrap();
        let jar = SignedCookieJar::new(state.key.clone()).add(criar_cookie_sessao(&jwt, false));
        let resp = jar.into_response();
        let sc = resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        let cookie = sc.split(';').next().unwrap().to_string();
        (router().with_state(state), cookie)
    }

    async fn get_pagina(app: Router, uri: &str, cookie: Option<&str>) -> (StatusCode, String) {
        let mut req = Request::builder().uri(uri);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        let r = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
        let status = r.status();
        let b = to_bytes(r.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(b.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn visitante_e_redirecionado_para_login() {
        let (app, _) = montar(|_| vec![]);
        let r = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(r.headers().get(header::LOCATION).unwrap(), "/login");
    }

    #[tokio::test]
    async fn carteira_vazia_mostra_zeros_mensagem_e_sem_lista() {
        let (app, c) = montar(|_| vec![]);
        let (s, h) = get_pagina(app, "/", Some(&c)).await;
        assert_eq!(s, StatusCode::OK);
        assert!(h.contains("R$ 0,00"));
        assert!(h.contains("0,00%"));
        assert!(h.contains("/ativos/novo"));
        assert!(h.contains("maria"));
        assert!(h.contains("action=\"/logout\""));
        assert!(!h.contains("<table"));
        assert!(!h.contains("DE-OUTRO"));
    }

    #[tokio::test]
    async fn resultado_negativo_tem_sinal_menos_e_valores_formatados() {
        let (app, c) = montar(|u| {
            vec![
                ativo(u, "Beta", TipoAtivo::Acao, 10, 100, Some(50)),
                ativo(u, "alfa", TipoAtivo::Fii, 1, 1000, None),
            ]
        });
        let (_, h) = get_pagina(app, "/", Some(&c)).await;
        // investido 2.000, atual 500, resultado -1.500 (-75,00%)
        assert!(h.contains("R$ 2.000,00"));
        assert!(h.contains("R$ 500,00"));
        assert!(h.contains("\u{2212}R$ 1.500,00"));
        assert!(h.contains("\u{2212}75,00%"));
        assert!(h.contains("resultado-negativo"));
        // aviso de incompleto cita o ativo sem valor
        assert!(h.contains("incompleto"));
        assert!(h.contains("alfa"));
        // indisponível por ativo
        assert!(h.contains("Indisponível"));
        // distribuição apenas dos tipos presentes
        assert!(h.contains("100,00%"));
        // ordenação padrão por nome (case-insensitive): alfa antes de Beta
        assert!(h.find("alfa").unwrap() < h.find("Beta").unwrap());
        // links de editar, atualizar valor e excluir (sem JS)
        assert!(h.contains("/ativos/") && h.contains("/editar"));
        assert!(h.contains("/valor-atual\">Atualizar valor</a>"));
        assert!(h.contains("/excluir\" class=\"botao botao-perigo\">Excluir</a>"));
        assert!(!h.contains("app.js"));
        assert!(!h.contains("<form method=\"post\" action=\"/ativos/"));
    }

    #[tokio::test]
    async fn filtro_ordem_e_avisos_de_parametros_invalidos() {
        let (app, c) = montar(|u| {
            vec![
                ativo(u, "Acao1", TipoAtivo::Acao, 1, 10, Some(20)),
                ativo(u, "Fii1", TipoAtivo::Fii, 1, 10, Some(5)),
            ]
        });
        let (_, h) = get_pagina(app.clone(), "/?tipo=FII", Some(&c)).await;
        assert!(h.contains("<td>Fii1</td>"));
        assert!(!h.contains("<td>Acao1</td>"));

        let (_, h) = get_pagina(app.clone(), "/?tipo=XYZ&ordem=lixo", Some(&c)).await;
        assert!(h.contains(crate::finance::AVISO_TIPO_INVALIDO));
        assert!(h.contains(crate::finance::AVISO_ORDENACAO_INVALIDA));
        assert!(h.contains("<td>Acao1</td>") && h.contains("<td>Fii1</td>"));

        let (_, h) = get_pagina(app, "/?ordem=resultado_percentual", Some(&c)).await;
        assert!(h.find("<td>Fii1</td>").unwrap() < h.find("<td>Acao1</td>").unwrap());
    }

    #[tokio::test]
    async fn paginacao_preserva_filtro_ordem_e_avisa_pagina_invalida() {
        let (app, c) = montar(|u| {
            (1..=25)
                .map(|i| ativo(u, &format!("N{i:02}"), TipoAtivo::Acao, 1, 10, Some(10)))
                .chain([ativo(u, "Fii1", TipoAtivo::Fii, 1, 10, Some(10))])
                .collect()
        });
        let (_, h) = get_pagina(app.clone(), "/?tipo=Acao&ordem=nome", Some(&c)).await;
        assert!(h.contains("Página 1 de 2"));
        assert!(
            h.contains("/?tipo=Acao&#38;ordem=nome&#38;pagina=2")
                || h.contains("/?tipo=Acao&ordem=nome&pagina=2")
        );
        assert!(!h.contains("<td>N21</td>"));
        // Exportação continua sem paginação.
        assert!(
            h.contains("href=\"/exportar.csv?tipo=Acao&#38;ordem=nome\"")
                || h.contains("href=\"/exportar.csv?tipo=Acao&ordem=nome\"")
        );

        let (_, h) = get_pagina(app.clone(), "/?tipo=Acao&pagina=2", Some(&c)).await;
        assert!(h.contains("<td>N21</td>") && h.contains("<td>N25</td>"));
        assert!(!h.contains("<td>N20</td>"));

        let (_, h) = get_pagina(app.clone(), "/?pagina=abc", Some(&c)).await;
        assert!(h.contains(crate::finance::AVISO_PAGINA_INVALIDA));
        let (_, h) = get_pagina(app, "/?pagina=99", Some(&c)).await;
        assert!(h.contains(crate::finance::AVISO_PAGINA_FORA_DO_INTERVALO));
        assert!(h.contains("Página 2 de 2"));
    }

    #[tokio::test]
    async fn mensagens_de_feedback_conhecidas_e_desconhecidas() {
        let (app, c) = montar(|_| vec![]);
        let (_, h) = get_pagina(app.clone(), "/?sucesso=excluido", Some(&c)).await;
        assert!(h.contains("Ativo excluído com sucesso"));
        let (_, h) = get_pagina(app.clone(), "/?erro=falha_persistencia", Some(&c)).await;
        assert!(h.contains("Não foi possível salvar"));
        let (_, h) = get_pagina(app, "/?sucesso=%3Cscript%3E&erro=xx", Some(&c)).await;
        assert!(!h.contains("<script>"));
        assert!(!h.contains("com sucesso"));
        assert!(!h.contains("Não foi possível salvar"));
    }

    #[test]
    fn formatadores_de_resultado() {
        assert_eq!(
            resultado_monetario(Decimal::new(-15000, 2)).texto,
            "\u{2212}R$ 150,00"
        );
        assert_eq!(resultado_monetario(Decimal::new(-1, 3)).texto, "R$ 0,00");
        assert_eq!(resultado_percentual(None).texto, "0,00%");
        assert_eq!(
            resultado_percentual(Some(Decimal::new(1234, 2))).classe,
            "resultado-positivo"
        );
    }
}
