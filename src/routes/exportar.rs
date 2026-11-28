//! Exportação CSV da carteira.

use axum::{
    extract::{Query, State},
    http::{header, HeaderValue},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::Deserialize;

use crate::app::AppState;
use crate::auth::middleware::UsuarioAutenticado;
use crate::error::AppError;
use crate::finance::{
    calcular_resultados, filtrar_por_tipo, ordenar_ativos, parse_ordenacao, parse_tipo,
};
use crate::models::AtivoComResultado;

/// Marca de ordem de bytes UTF-8 (para o Excel reconhecer a codificação).
const BOM: &str = "\u{FEFF}";

/// Cabeçalho das colunas.
const COLUNAS: [&str; 10] = [
    "Nome",
    "Tipo",
    "Quantidade",
    "Preço médio",
    "Valor investido",
    "Valor atual",
    "Valor da posição",
    "Resultado",
    "Resultado (%)",
    "Data de aquisição",
];

/// Rotas de exportação.
pub fn router() -> Router<AppState> {
    Router::new().route("/exportar.csv", get(exportar_csv))
}

/// Parâmetros de consulta (mesmos do Dashboard). Inválidos caem no padrão.
#[derive(Debug, Default, Deserialize)]
pub struct ExportarParams {
    pub tipo: Option<String>,
    pub ordem: Option<String>,
}

/// Neutraliza injeção de fórmula em células de texto.
fn neutralizar_formula(texto: &str) -> String {
    match texto.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{texto}"),
        _ => texto.to_string(),
    }
}

/// Escapa uma célula para CSV com separador `;`.
fn escapar_celula(texto: &str) -> String {
    if texto.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", texto.replace('"', "\"\""))
    } else {
        texto.to_string()
    }
}

fn celula_texto(texto: &str) -> String {
    escapar_celula(&neutralizar_formula(texto))
}

/// Decimal com `casas` casas fixas e vírgula decimal, sem separador de milhar.
fn decimal_fixo(valor: Decimal, casas: u32) -> String {
    let arred = valor.round_dp_with_strategy(casas, RoundingStrategy::MidpointAwayFromZero);
    let texto = format!("{:.*}", casas as usize, arred.abs());
    let sinal = if arred.is_sign_negative() && !arred.is_zero() {
        "-"
    } else {
        ""
    };
    format!("{sinal}{}", texto.replace('.', ","))
}

fn opcional(valor: Option<Decimal>, casas: u32) -> String {
    valor.map(|v| decimal_fixo(v, casas)).unwrap_or_default()
}

/// Gera o CSV (com BOM, linhas terminadas em CRLF). Função pura.
pub fn gerar_csv(ativos: &[AtivoComResultado]) -> String {
    let mut saida = String::from(BOM);
    saida.push_str(&COLUNAS.join(";"));
    saida.push_str("\r\n");
    for a in ativos {
        let quantidade = a.ativo.quantidade.normalize().to_string().replace('.', ",");
        let celulas = [
            celula_texto(&a.ativo.nome),
            celula_texto(a.ativo.tipo.como_texto()),
            quantidade,
            decimal_fixo(a.ativo.preco_medio, 2),
            decimal_fixo(a.valor_investido, 2),
            opcional(a.ativo.valor_atual, 2),
            opcional(a.valor_atual_total, 2),
            opcional(a.resultado_absoluto, 2),
            opcional(a.resultado_percentual, 2),
            a.ativo.data_aquisicao.format("%Y-%m-%d").to_string(),
        ];
        saida.push_str(&celulas.join(";"));
        saida.push_str("\r\n");
    }
    saida
}

async fn exportar_csv(
    State(state): State<AppState>,
    UsuarioAutenticado(sessao): UsuarioAutenticado,
    Query(params): Query<ExportarParams>,
) -> Result<Response, AppError> {
    let todos = state.repo.listar_ativos_do_usuario(sessao.id).await?;
    let (tipo, _) = parse_tipo(params.tipo.as_deref());
    let (criterio, _) = parse_ordenacao(params.ordem.as_deref());
    let linhas = ordenar_ativos(calcular_resultados(filtrar_por_tipo(todos, tipo)), criterio);
    let csv = gerar_csv(&linhas);
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/csv; charset=utf-8"),
            ),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"rustyield-carteira.csv\""),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        csv,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finance::calcular_resultado_ativo;
    use crate::models::{Ativo, TipoAtivo};
    use chrono::{NaiveDate, Utc};
    use uuid::Uuid;

    fn ativo(nome: &str, valor_atual: Option<Decimal>) -> AtivoComResultado {
        calcular_resultado_ativo(Ativo {
            id: Uuid::new_v4(),
            user_id: Uuid::new_v4(),
            nome: nome.into(),
            tipo: TipoAtivo::Acao,
            quantidade: Decimal::new(1050, 2),
            preco_medio: Decimal::new(3025, 2),
            valor_atual,
            data_aquisicao: NaiveDate::from_ymd_opt(2024, 1, 10).unwrap(),
            criado_em: Utc::now(),
            atualizado_em: Utc::now(),
        })
    }

    #[test]
    fn cabecalho_bom_e_linha_com_decimais_em_virgula() {
        let csv = gerar_csv(&[ativo("PETR4", Some(Decimal::new(4000, 2)))]);
        assert!(csv.starts_with('\u{FEFF}'));
        let linhas: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(
            linhas[0].trim_start_matches('\u{FEFF}'),
            "Nome;Tipo;Quantidade;Preço médio;Valor investido;Valor atual;Valor da posição;Resultado;Resultado (%);Data de aquisição"
        );
        assert_eq!(
            linhas[1],
            "PETR4;Acao;10,5;30,25;317,63;40,00;420,00;102,38;32,23;2024-01-10"
        );
        assert_eq!(linhas[2], "");
    }

    #[test]
    fn valor_atual_indisponivel_gera_celulas_vazias() {
        let csv = gerar_csv(&[ativo("X", None)]);
        let linha = csv.split("\r\n").nth(1).unwrap();
        assert_eq!(linha, "X;Acao;10,5;30,25;317,63;;;;;2024-01-10");
    }

    #[test]
    fn nome_com_formula_e_neutralizado() {
        let csv = gerar_csv(&[ativo("=HYPERLINK(\"http://x\")", None)]);
        let linha = csv.split("\r\n").nth(1).unwrap();
        assert!(
            linha.starts_with("\"'=HYPERLINK(\"\"http://x\"\")\";Acao;"),
            "{linha}"
        );
        for c in ["+1", "-1", "@a", "\tx", "\rx"] {
            assert!(neutralizar_formula(c).starts_with('\''));
        }
        assert_eq!(neutralizar_formula("normal"), "normal");
    }

    #[test]
    fn nome_com_ponto_e_virgula_aspas_e_quebra_de_linha_e_escapado() {
        let csv = gerar_csv(&[
            ativo("A;B", None),
            ativo("diz \"oi\"", None),
            ativo("l1\nl2", None),
        ]);
        let linhas: Vec<&str> = csv.split("\r\n").collect();
        assert!(linhas[1].starts_with("\"A;B\";Acao;"));
        assert!(linhas[2].starts_with("\"diz \"\"oi\"\"\";Acao;"));
        assert!(linhas[3].starts_with("\"l1\nl2\";Acao;"));
    }

    #[test]
    fn resultado_negativo_mantem_sinal_sem_apostrofo() {
        let csv = gerar_csv(&[ativo("Z", Some(Decimal::new(1000, 2)))]);
        let linha = csv.split("\r\n").nth(1).unwrap();
        assert!(linha.contains(";-"), "{linha}");
        assert!(!linha.contains('\''));
    }

    // ---- Rota ----

    use std::sync::Arc;

    use async_trait::async_trait;
    use axum::{
        body::{to_bytes, Body},
        http::{Request, StatusCode},
    };
    use axum_extra::extract::cookie::SignedCookieJar;
    use tower::ServiceExt;

    use crate::auth::{emitir_jwt, middleware::criar_cookie_sessao};
    use crate::config::Config;
    use crate::models::{AtivoValidado, NovoAtivo, NovoUsuario, Usuario};
    use crate::repository::{RepoError, Repositorio};

    const SEGREDO: &str = "segredo-de-teste-com-tamanho-suficiente";

    struct Fake {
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
        async fn buscar_usuario_por_id(&self, _: Uuid) -> Result<Option<Usuario>, RepoError> {
            unimplemented!()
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

    fn base(user: Uuid, nome: &str, tipo: TipoAtivo) -> Ativo {
        Ativo {
            id: Uuid::new_v4(),
            user_id: user,
            nome: nome.into(),
            tipo,
            quantidade: Decimal::ONE,
            preco_medio: Decimal::TEN,
            valor_atual: Some(Decimal::TEN),
            data_aquisicao: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            criado_em: Utc::now(),
            atualizado_em: Utc::now(),
        }
    }

    fn montar() -> (Router, String) {
        let user = Uuid::new_v4();
        let ativos = vec![
            base(user, "Beta", TipoAtivo::Acao),
            base(user, "alfa", TipoAtivo::Fii),
            base(Uuid::new_v4(), "DE-OUTRO", TipoAtivo::Acao),
        ];
        let config = Config {
            database_url: "x".into(),
            jwt_secret: SEGREDO.into(),
            port: 80,
            cookie_secure: false,
        };
        let state = AppState::new(Arc::new(Fake { ativos }), config);
        let jwt = emitir_jwt(user, SEGREDO).unwrap();
        let resp = SignedCookieJar::new(state.key.clone())
            .add(criar_cookie_sessao(&jwt, false))
            .into_response();
        let sc = resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        let cookie = sc.split(';').next().unwrap().to_string();
        (router().with_state(state), cookie)
    }

    async fn get_csv(app: Router, uri: &str, cookie: Option<&str>) -> (StatusCode, Response) {
        let mut req = Request::builder().uri(uri);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        let r = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
        (r.status(), r)
    }

    async fn corpo(r: Response) -> String {
        String::from_utf8(to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap()
    }

    #[tokio::test]
    async fn visitante_e_redirecionado_para_login() {
        let (app, _) = montar();
        let (s, r) = get_csv(app, "/exportar.csv", None).await;
        assert_eq!(s, StatusCode::SEE_OTHER);
        assert_eq!(r.headers()[header::LOCATION], "/login");
    }

    #[tokio::test]
    async fn rota_devolve_cabecalhos_e_so_ativos_do_usuario() {
        let (app, c) = montar();
        let (s, r) = get_csv(app, "/exportar.csv", Some(&c)).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(r.headers()[header::CONTENT_TYPE], "text/csv; charset=utf-8");
        assert_eq!(
            r.headers()[header::CONTENT_DISPOSITION],
            "attachment; filename=\"rustyield-carteira.csv\""
        );
        let t = corpo(r).await;
        assert!(t.starts_with('\u{FEFF}'));
        assert!(!t.contains("DE-OUTRO"));
        assert!(t.find("alfa").unwrap() < t.find("Beta").unwrap());
    }

    #[tokio::test]
    async fn rota_respeita_filtro_e_cai_no_padrao_com_parametros_invalidos() {
        let (app, c) = montar();
        let (s, r) = get_csv(app.clone(), "/exportar.csv?tipo=FII", Some(&c)).await;
        assert_eq!(s, StatusCode::OK);
        let t = corpo(r).await;
        assert!(t.contains("alfa") && !t.contains("Beta"));

        let (s, r) = get_csv(app, "/exportar.csv?tipo=XYZ&ordem=lixo", Some(&c)).await;
        assert_eq!(s, StatusCode::OK);
        let t = corpo(r).await;
        assert!(t.contains("alfa") && t.contains("Beta"));
    }
}
