mod common;

use proptest::prelude::*;
use rust_decimal::Decimal;
use rustyield::finance::{calcular_resultados, ordenar_ativos, CriterioOrdenacao};
use rustyield::models::AtivoComResultado;

fn criterio() -> impl Strategy<Value = CriterioOrdenacao> {
    prop_oneof![
        Just(CriterioOrdenacao::Nome),
        Just(CriterioOrdenacao::ValorAtual),
        Just(CriterioOrdenacao::ResultadoPercentual),
    ]
}

/// Chaves opcionais: `Some` vem antes de `None`, e `Some` é crescente.
fn crescente_opcional(chaves: &[Option<Decimal>]) -> bool {
    chaves.windows(2).all(|w| match (w[0], w[1]) {
        (Some(a), Some(b)) => a <= b,
        (Some(_), None) | (None, None) => true,
        (None, Some(_)) => false,
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 8: Ordenação preserva o conjunto de ativos e respeita o critério
    // **Validates: Requirements 9.7**
    #[test]
    fn p8_ordenacao_preserva_conjunto_e_respeita_criterio(
        ativos in common::lista_ativos(),
        crit in criterio(),
    ) {
        let entrada: Vec<AtivoComResultado> = calcular_resultados(ativos);
        let saida = ordenar_ativos(entrada.clone(), crit);

        // Mesmo multiconjunto (por id).
        let mut ids_in: Vec<_> = entrada.iter().map(|a| a.ativo.id).collect();
        let mut ids_out: Vec<_> = saida.iter().map(|a| a.ativo.id).collect();
        ids_in.sort();
        ids_out.sort();
        prop_assert_eq!(ids_in, ids_out);

        // Ordem crescente conforme o critério.
        match crit {
            CriterioOrdenacao::Nome => {
                let nomes: Vec<String> =
                    saida.iter().map(|a| a.ativo.nome.to_lowercase()).collect();
                prop_assert!(nomes.windows(2).all(|w| w[0] <= w[1]), "nomes: {:?}", nomes);
            }
            CriterioOrdenacao::ValorAtual => {
                let chaves: Vec<_> = saida.iter().map(|a| a.valor_atual_total).collect();
                prop_assert!(crescente_opcional(&chaves), "chaves: {:?}", chaves);
            }
            CriterioOrdenacao::ResultadoPercentual => {
                let chaves: Vec<_> = saida.iter().map(|a| a.resultado_percentual).collect();
                prop_assert!(crescente_opcional(&chaves), "chaves: {:?}", chaves);
            }
        }
    }
}
