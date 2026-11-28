//! Cálculo da carteira (totais, resultado, ordenação e filtro).

use std::cmp::Ordering;
use std::collections::BTreeMap;

use rust_decimal::Decimal;
use uuid::Uuid;

use crate::models::{Ativo, AtivoComResultado, TipoAtivo};

/// Resumo agregado da carteira. Todos os valores em `Decimal`, sem
/// arredondamento (o arredondamento ocorre só na apresentação).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumoCarteira {
    /// Soma de `quantidade * preco_medio` de todos os ativos.
    pub valor_total_investido: Decimal,
    /// Soma de `quantidade * valor_atual` dos ativos com valor atual disponível.
    pub valor_total_atual: Decimal,
    /// `valor_total_atual - valor_total_investido` (pode ser negativo).
    pub resultado_absoluto: Decimal,
    /// `None` quando o investido é zero (a apresentação mostra 0,00%).
    pub resultado_percentual: Option<Decimal>,
    /// Valor atual por tipo, apenas de ativos com valor atual disponível.
    pub totais_por_tipo: BTreeMap<TipoAtivo, Decimal>,
    /// Ids dos ativos com valor atual indisponível.
    pub ativos_sem_valor_atual: Vec<Uuid>,
}

/// Calcula o resumo da carteira. Função pura, independente da ordem dos ativos
/// (exceto a ordem de `ativos_sem_valor_atual`, que segue a da entrada).
pub fn calcular_resumo(ativos: &[Ativo]) -> ResumoCarteira {
    let mut investido = Decimal::ZERO;
    let mut atual = Decimal::ZERO;
    let mut totais_por_tipo: BTreeMap<TipoAtivo, Decimal> = BTreeMap::new();
    let mut sem_valor = Vec::new();

    for a in ativos {
        investido += a.quantidade * a.preco_medio;
        match a.valor_atual {
            Some(v) => {
                let total = a.quantidade * v;
                atual += total;
                *totais_por_tipo.entry(a.tipo).or_insert(Decimal::ZERO) += total;
            }
            None => sem_valor.push(a.id),
        }
    }

    let resultado_absoluto = atual - investido;
    let resultado_percentual = if investido.is_zero() {
        None
    } else {
        Some(resultado_absoluto / investido * Decimal::ONE_HUNDRED)
    };

    ResumoCarteira {
        valor_total_investido: investido,
        valor_total_atual: atual,
        resultado_absoluto,
        resultado_percentual,
        totais_por_tipo,
        ativos_sem_valor_atual: sem_valor,
    }
}

/// Percentual de participação de um total de tipo no valor total atual;
/// zero quando o valor total atual é zero.
pub fn percentual_participacao(total_tipo: Decimal, valor_total_atual: Decimal) -> Decimal {
    if valor_total_atual.is_zero() {
        Decimal::ZERO
    } else {
        total_tipo / valor_total_atual * Decimal::ONE_HUNDRED
    }
}

/// Mensagem exibida quando o parâmetro de tipo é inválido (Requirement 9.6).
pub const AVISO_TIPO_INVALIDO: &str = "O tipo informado é inválido; exibindo todos os ativos.";
/// Mensagem exibida quando o parâmetro de ordenação é inválido (Requirement 9.8).
pub const AVISO_ORDENACAO_INVALIDA: &str =
    "O critério de ordenação informado é inválido; ordenando por nome.";

/// Critério de ordenação do Dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CriterioOrdenacao {
    #[default]
    Nome,
    ValorAtual,
    ResultadoPercentual,
}

impl CriterioOrdenacao {
    /// Valor aceito no parâmetro de consulta `ordenar`.
    pub const fn como_texto(self) -> &'static str {
        match self {
            CriterioOrdenacao::Nome => "nome",
            CriterioOrdenacao::ValorAtual => "valor_atual",
            CriterioOrdenacao::ResultadoPercentual => "resultado_percentual",
        }
    }
}

/// Interpreta o parâmetro de ordenação. Ausente ou vazio: ordenação padrão por
/// nome, sem aviso. Valor inválido: ordenação por nome com aviso.
pub fn parse_ordenacao(param: Option<&str>) -> (CriterioOrdenacao, Option<&'static str>) {
    match param.map(str::trim) {
        None | Some("") => (CriterioOrdenacao::Nome, None),
        Some("nome") => (CriterioOrdenacao::Nome, None),
        Some("valor_atual") => (CriterioOrdenacao::ValorAtual, None),
        Some("resultado_percentual") => (CriterioOrdenacao::ResultadoPercentual, None),
        Some(_) => (CriterioOrdenacao::Nome, Some(AVISO_ORDENACAO_INVALIDA)),
    }
}

/// Quantidade fixa de ativos por página do Dashboard.
pub const TAMANHO_PAGINA: usize = 20;

/// Mensagem exibida quando o parâmetro `pagina` não é um inteiro positivo.
pub const AVISO_PAGINA_INVALIDA: &str =
    "O número da página informado é inválido; exibindo a página 1.";

/// Mensagem exibida quando `pagina` excede o total de páginas.
pub const AVISO_PAGINA_FORA_DO_INTERVALO: &str =
    "A página informada não existe; exibindo a página válida mais próxima.";

/// Interpreta o parâmetro `pagina`. Ausente ou vazio: página 1, sem aviso.
/// Não numérico, zero ou negativo: página 1 com aviso. Números muito grandes
/// saturam em `usize::MAX` (tratados como fora do intervalo por [`paginar`]).
pub fn parse_pagina(param: Option<&str>) -> (usize, Option<&'static str>) {
    match param.map(str::trim) {
        None | Some("") => (1, None),
        Some(t) if t.chars().all(|c| c.is_ascii_digit()) => match t.parse::<usize>() {
            Ok(0) => (1, Some(AVISO_PAGINA_INVALIDA)),
            Ok(n) => (n, None),
            Err(_) => (usize::MAX, None),
        },
        Some(_) => (1, Some(AVISO_PAGINA_INVALIDA)),
    }
}

/// Resultado da paginação de uma lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pagina<T> {
    pub itens: Vec<T>,
    /// Página efetivamente exibida, sempre em `[1, total_paginas]`.
    pub pagina: usize,
    /// Total de páginas (no mínimo 1, mesmo para lista vazia).
    pub total_paginas: usize,
    /// Aviso quando a página pedida estava fora do intervalo.
    pub aviso: Option<&'static str>,
}

/// Fatia `itens` em páginas de `tamanho` (mínimo 1). Se `pagina` for 0 ou
/// maior que o total, usa a página válida mais próxima, com aviso para
/// `pagina > total`.
pub fn paginar<T>(itens: Vec<T>, pagina: usize, tamanho: usize) -> Pagina<T> {
    let tamanho = tamanho.max(1);
    let total_paginas = itens.len().div_ceil(tamanho).max(1);
    let efetiva = pagina.clamp(1, total_paginas);
    let aviso = (pagina > total_paginas).then_some(AVISO_PAGINA_FORA_DO_INTERVALO);
    let inicio = (efetiva - 1) * tamanho;
    let itens = itens.into_iter().skip(inicio).take(tamanho).collect();
    Pagina {
        itens,
        pagina: efetiva,
        total_paginas,
        aviso,
    }
}

/// Interpreta o parâmetro de tipo. Ausente ou vazio: sem filtro, sem aviso.
/// Valor inválido: filtro ignorado (`None`) com aviso.
pub fn parse_tipo(param: Option<&str>) -> (Option<TipoAtivo>, Option<&'static str>) {
    match param.map(str::trim) {
        None | Some("") => (None, None),
        Some(t) => match t.parse::<TipoAtivo>() {
            Ok(tipo) => (Some(tipo), None),
            Err(_) => (None, Some(AVISO_TIPO_INVALIDO)),
        },
    }
}

/// Calcula valor investido, valor atual da posição e resultado de um ativo.
/// Percentual = (atual - investido) / investido * 100; `None` quando o valor
/// atual está indisponível ou o investido é zero.
pub fn calcular_resultado_ativo(ativo: Ativo) -> AtivoComResultado {
    let valor_investido = ativo.quantidade * ativo.preco_medio;
    let valor_atual_total = ativo.valor_atual.map(|v| ativo.quantidade * v);
    let resultado_absoluto = valor_atual_total.map(|v| v - valor_investido);
    let resultado_percentual = match resultado_absoluto {
        Some(r) if !valor_investido.is_zero() => Some(r / valor_investido * Decimal::ONE_HUNDRED),
        _ => None,
    };
    AtivoComResultado {
        ativo,
        valor_investido,
        valor_atual_total,
        resultado_absoluto,
        resultado_percentual,
    }
}

/// Calcula o resultado de cada ativo, preservando a ordem da entrada.
pub fn calcular_resultados(ativos: Vec<Ativo>) -> Vec<AtivoComResultado> {
    ativos.into_iter().map(calcular_resultado_ativo).collect()
}

/// Ordena de forma crescente (estável). Nome: sem diferenciar maiúsculas e
/// minúsculas. Demais critérios: numérico, com valores indisponíveis ao final.
pub fn ordenar_ativos(
    mut ativos: Vec<AtivoComResultado>,
    criterio: CriterioOrdenacao,
) -> Vec<AtivoComResultado> {
    fn por_opcional(a: Option<Decimal>, b: Option<Decimal>) -> Ordering {
        match (a, b) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
    }

    match criterio {
        CriterioOrdenacao::Nome => {
            ativos.sort_by_cached_key(|a| a.ativo.nome.to_lowercase());
        }
        CriterioOrdenacao::ValorAtual => {
            ativos.sort_by(|a, b| por_opcional(a.valor_atual_total, b.valor_atual_total));
        }
        CriterioOrdenacao::ResultadoPercentual => {
            ativos.sort_by(|a, b| por_opcional(a.resultado_percentual, b.resultado_percentual));
        }
    }
    ativos
}

/// Mantém somente os ativos do tipo informado; `None` não filtra.
pub fn filtrar_por_tipo(ativos: Vec<Ativo>, tipo: Option<TipoAtivo>) -> Vec<Ativo> {
    match tipo {
        Some(t) => ativos.into_iter().filter(|a| a.tipo == t).collect(),
        None => ativos,
    }
}

#[cfg(test)]
mod tests_ordenacao {
    use super::*;
    use chrono::{NaiveDate, Utc};

    fn dec(n: i64) -> Decimal {
        Decimal::from(n)
    }

    fn ativo(nome: &str, tipo: TipoAtivo, qtd: i64, pm: i64, atual: Option<i64>) -> Ativo {
        Ativo {
            id: Uuid::new_v4(),
            user_id: Uuid::nil(),
            nome: nome.into(),
            tipo,
            quantidade: dec(qtd),
            preco_medio: dec(pm),
            valor_atual: atual.map(dec),
            data_aquisicao: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            criado_em: Utc::now(),
            atualizado_em: Utc::now(),
        }
    }

    fn nomes(v: &[AtivoComResultado]) -> Vec<&str> {
        v.iter().map(|a| a.ativo.nome.as_str()).collect()
    }

    fn amostra() -> Vec<Ativo> {
        vec![
            ativo("bbb", TipoAtivo::Acao, 1, 100, Some(150)), // +50%
            ativo("Ccc", TipoAtivo::Fii, 1, 100, None),
            ativo("Aaa", TipoAtivo::Acao, 2, 100, Some(60)), // valor 120, -40%
            ativo("ddd", TipoAtivo::Cripto, 1, 100, Some(110)), // valor 110, +10%
        ]
    }

    #[test]
    fn resultado_do_ativo() {
        let r = calcular_resultado_ativo(ativo("a", TipoAtivo::Acao, 2, 100, Some(150)));
        assert_eq!(r.valor_investido, dec(200));
        assert_eq!(r.valor_atual_total, Some(dec(300)));
        assert_eq!(r.resultado_absoluto, Some(dec(100)));
        assert_eq!(r.resultado_percentual, Some(dec(50)));
    }

    #[test]
    fn resultado_indisponivel_sem_valor_atual() {
        let r = calcular_resultado_ativo(ativo("a", TipoAtivo::Acao, 2, 100, None));
        assert_eq!(r.valor_atual_total, None);
        assert_eq!(r.resultado_absoluto, None);
        assert_eq!(r.resultado_percentual, None);
    }

    #[test]
    fn ordena_por_nome_sem_diferenciar_caixa() {
        let o = ordenar_ativos(calcular_resultados(amostra()), CriterioOrdenacao::Nome);
        assert_eq!(nomes(&o), vec!["Aaa", "bbb", "Ccc", "ddd"]);
    }

    #[test]
    fn ordena_por_valor_atual_com_indisponiveis_ao_final() {
        let o = ordenar_ativos(
            calcular_resultados(amostra()),
            CriterioOrdenacao::ValorAtual,
        );
        assert_eq!(nomes(&o), vec!["ddd", "Aaa", "bbb", "Ccc"]);
    }

    #[test]
    fn ordena_por_resultado_percentual_com_indisponiveis_ao_final() {
        let o = ordenar_ativos(
            calcular_resultados(amostra()),
            CriterioOrdenacao::ResultadoPercentual,
        );
        assert_eq!(nomes(&o), vec!["Aaa", "ddd", "bbb", "Ccc"]);
    }

    #[test]
    fn filtra_por_tipo() {
        let f = filtrar_por_tipo(amostra(), Some(TipoAtivo::Acao));
        assert_eq!(f.len(), 2);
        assert!(f.iter().all(|a| a.tipo == TipoAtivo::Acao));
        assert_eq!(filtrar_por_tipo(amostra(), None).len(), 4);
    }

    #[test]
    fn parse_ordenacao_valida_ausente_e_invalida() {
        assert_eq!(
            parse_ordenacao(Some("valor_atual")),
            (CriterioOrdenacao::ValorAtual, None)
        );
        assert_eq!(
            parse_ordenacao(Some("resultado_percentual")),
            (CriterioOrdenacao::ResultadoPercentual, None)
        );
        assert_eq!(parse_ordenacao(None), (CriterioOrdenacao::Nome, None));
        assert_eq!(
            parse_ordenacao(Some("xpto")),
            (CriterioOrdenacao::Nome, Some(AVISO_ORDENACAO_INVALIDA))
        );
    }

    #[test]
    fn parse_tipo_valido_ausente_e_invalido() {
        assert_eq!(parse_tipo(Some("FII")), (Some(TipoAtivo::Fii), None));
        assert_eq!(parse_tipo(None), (None, None));
        assert_eq!(parse_tipo(Some("")), (None, None));
        assert_eq!(parse_tipo(Some("acoes")), (None, Some(AVISO_TIPO_INVALIDO)));
    }
}

#[cfg(test)]
mod tests_resumo {
    use super::*;
    use chrono::{NaiveDate, Utc};

    fn dec(n: i64) -> Decimal {
        Decimal::from(n)
    }

    fn ativo(tipo: TipoAtivo, qtd: Decimal, pm: Decimal, atual: Option<Decimal>) -> Ativo {
        Ativo {
            id: Uuid::new_v4(),
            user_id: Uuid::nil(),
            nome: "x".into(),
            tipo,
            quantidade: qtd,
            preco_medio: pm,
            valor_atual: atual,
            data_aquisicao: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            criado_em: Utc::now(),
            atualizado_em: Utc::now(),
        }
    }

    #[test]
    fn carteira_vazia_retorna_zeros() {
        let r = calcular_resumo(&[]);
        assert_eq!(r.valor_total_investido, Decimal::ZERO);
        assert_eq!(r.valor_total_atual, Decimal::ZERO);
        assert_eq!(r.resultado_absoluto, Decimal::ZERO);
        assert_eq!(r.resultado_percentual, None);
        assert!(r.totais_por_tipo.is_empty());
        assert!(r.ativos_sem_valor_atual.is_empty());
    }

    #[test]
    fn varios_ativos_com_um_sem_valor_atual() {
        let a = ativo(TipoAtivo::Acao, dec(10), dec(10), Some(dec(12)));
        let b = ativo(TipoAtivo::Fii, dec(2), dec(50), Some(dec(40)));
        let c = ativo(TipoAtivo::Acao, dec(1), dec(100), None);
        let r = calcular_resumo(&[a, b, c.clone()]);
        assert_eq!(r.valor_total_investido, dec(300));
        assert_eq!(r.valor_total_atual, dec(200));
        assert_eq!(r.resultado_absoluto, dec(-100));
        assert_eq!(
            r.resultado_percentual,
            Some(dec(-100) / dec(300) * dec(100))
        );
        assert_eq!(r.totais_por_tipo[&TipoAtivo::Acao], dec(120));
        assert_eq!(r.totais_por_tipo[&TipoAtivo::Fii], dec(80));
        assert_eq!(r.ativos_sem_valor_atual, vec![c.id]);
    }

    #[test]
    fn participacao_zero_quando_atual_zero() {
        assert_eq!(percentual_participacao(dec(0), dec(0)), Decimal::ZERO);
        assert_eq!(percentual_participacao(dec(25), dec(100)), dec(25));
    }
}
