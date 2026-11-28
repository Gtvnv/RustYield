mod common;

use std::collections::BTreeMap;

use proptest::prelude::*;
use rust_decimal::Decimal;
use rustyield::finance::{calcular_resumo, percentual_participacao};
use rustyield::models::{Ativo, TipoAtivo};

/// Lista em que o valor atual total tende a ser zero: cada ativo fica sem valor
/// atual, com valor atual zero ou com quantidade zero.
fn lista_atual_zero() -> impl Strategy<Value = Vec<Ativo>> {
    let item = (common::ativo(), 0u8..3).prop_map(|(mut a, modo)| {
        match modo {
            0 => a.valor_atual = None,
            1 => a.valor_atual = Some(Decimal::ZERO),
            _ => a.quantidade = Decimal::ZERO,
        }
        a
    });
    proptest::collection::vec(item, 0..=15)
}

fn esperado_por_tipo(ativos: &[Ativo]) -> BTreeMap<TipoAtivo, Decimal> {
    let mut m = BTreeMap::new();
    for a in ativos {
        if let Some(v) = a.valor_atual {
            *m.entry(a.tipo).or_insert(Decimal::ZERO) += a.quantidade * v;
        }
    }
    m
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 5: Totais por tipo refletem apenas ativos com valor atual disponível
    // **Validates: Requirements 8.6, 8.9**
    #[test]
    fn p5_totais_por_tipo_somam_apenas_ativos_com_valor_atual(ativos in common::lista_ativos()) {
        let r = calcular_resumo(&ativos);
        let esperado = esperado_por_tipo(&ativos);
        prop_assert_eq!(&r.totais_por_tipo, &esperado);
        for tipo in TipoAtivo::TODOS {
            let soma: Decimal = ativos
                .iter()
                .filter(|a| a.tipo == tipo)
                .filter_map(|a| a.valor_atual.map(|v| a.quantidade * v))
                .sum();
            let obtido = r.totais_por_tipo.get(&tipo).copied().unwrap_or(Decimal::ZERO);
            prop_assert_eq!(obtido, soma);
        }
    }

    // Feature: rust-investment-portfolio, Property 5: Totais por tipo refletem apenas ativos com valor atual disponível
    // **Validates: Requirements 8.6, 8.9**
    #[test]
    fn p5_participacao_zero_quando_valor_total_atual_zero(ativos in lista_atual_zero()) {
        let r = calcular_resumo(&ativos);
        prop_assert_eq!(r.valor_total_atual, Decimal::ZERO);
        for total in r.totais_por_tipo.values() {
            prop_assert_eq!(percentual_participacao(*total, r.valor_total_atual), Decimal::ZERO);
        }
        for tipo in TipoAtivo::TODOS {
            prop_assert_eq!(percentual_participacao(Decimal::ZERO, r.valor_total_atual), Decimal::ZERO);
            let _ = tipo;
        }
    }
}
