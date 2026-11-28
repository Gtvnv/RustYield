//! Geradores `proptest` compartilhados pelos testes de integração/propriedade.
//!
//! Cada teste de integração usa apenas parte deste módulo.
#![allow(dead_code)]

pub mod db;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use proptest::prelude::*;
use rust_decimal::Decimal;
use uuid::Uuid;

use rustyield::models::{Ativo, TipoAtivo};

/// Maior valor monetário em centavos: 999.999.999,99.
pub const MAX_CENTAVOS: i64 = 99_999_999_999;
/// Maior quantidade na menor unidade (8 casas): 999.999.999,99999999.
pub const MAX_QUANTIDADE_UNIDADES: i64 = 99_999_999_999_999_999;

/// Decimal monetário em [0, 999.999.999,99], sempre com escala 2.
pub fn decimal_monetario() -> impl Strategy<Value = Decimal> {
    (0..=MAX_CENTAVOS).prop_map(|c| Decimal::new(c, 2))
}

/// Quantidade em [0, 999.999.999,99999999] com escala de 0 a 8 casas.
pub fn decimal_quantidade() -> impl Strategy<Value = Decimal> {
    (0u32..=8).prop_flat_map(|escala| {
        // Maior mantissa para que o valor não ultrapasse 999.999.999,99999999.
        let max = 10i64.pow(9 + escala) - 1;
        (0..=max).prop_map(move |m| Decimal::new(m, escala))
    })
}

pub fn tipo_ativo() -> impl Strategy<Value = TipoAtivo> {
    proptest::sample::select(TipoAtivo::TODOS.to_vec())
}

fn data_base() -> NaiveDate {
    NaiveDate::from_ymd_opt(2000, 1, 1).unwrap()
}

/// Datas entre 2000-01-01 e ~2040.
pub fn data_aquisicao() -> impl Strategy<Value = NaiveDate> {
    (0i64..=14_600).prop_map(|d| data_base() + Duration::days(d))
}

fn instante() -> DateTime<Utc> {
    DateTime::<Utc>::from_timestamp(1_700_000_000, 0).unwrap()
}

/// Ativo com `valor_atual` opcional (≈ 1 em 4 indisponível).
pub fn ativo() -> impl Strategy<Value = Ativo> {
    (
        any::<u128>(),
        any::<u128>(),
        "[A-Za-z][A-Za-z0-9 ]{0,18}",
        tipo_ativo(),
        decimal_quantidade(),
        decimal_monetario(),
        proptest::option::weighted(0.75, decimal_monetario()),
        data_aquisicao(),
    )
        .prop_map(
            |(id, user_id, nome, tipo, quantidade, preco_medio, valor_atual, data_aquisicao)| {
                Ativo {
                    id: Uuid::from_u128(id),
                    user_id: Uuid::from_u128(user_id),
                    nome,
                    tipo,
                    quantidade,
                    preco_medio,
                    valor_atual,
                    data_aquisicao,
                    criado_em: instante(),
                    atualizado_em: instante(),
                }
            },
        )
}

/// Lista de ativos (0 a `max` itens).
pub fn lista_ativos_ate(max: usize) -> impl Strategy<Value = Vec<Ativo>> {
    proptest::collection::vec(ativo(), 0..=max)
}

/// Lista de ativos (0 a 20 itens).
pub fn lista_ativos() -> impl Strategy<Value = Vec<Ativo>> {
    lista_ativos_ate(20)
}

/// Embaralha (Fisher-Yates) de forma determinística a partir da seed (xorshift64*).
pub fn embaralhar_com_seed<T>(mut itens: Vec<T>, seed: u64) -> Vec<T> {
    let mut estado = seed | 1;
    let mut proximo = move || {
        estado ^= estado >> 12;
        estado ^= estado << 25;
        estado ^= estado >> 27;
        estado.wrapping_mul(0x2545_F491_4F6C_DD1D)
    };
    for i in (1..itens.len()).rev() {
        let j = (proximo() % (i as u64 + 1)) as usize;
        itens.swap(i, j);
    }
    itens
}

/// Permutação (com seed controlada pelo gerador) de uma lista fixa.
pub fn permutacao_de<T: Clone + std::fmt::Debug + 'static>(
    lista: Vec<T>,
) -> impl Strategy<Value = Vec<T>> {
    any::<u64>().prop_map(move |seed| embaralhar_com_seed(lista.clone(), seed))
}

/// Par (lista de ativos, permutação da mesma lista).
pub fn lista_e_permutacao() -> impl Strategy<Value = (Vec<Ativo>, Vec<Ativo>)> {
    (lista_ativos(), any::<u64>()).prop_map(|(lista, seed)| {
        let permutada = embaralhar_com_seed(lista.clone(), seed);
        (lista, permutada)
    })
}

/// Texto de decimal válido (ponto ou vírgula) com `casas` casas decimais.
fn texto_decimal(inteiro: u64, casas: u32, frac: u64, sep: char) -> String {
    if casas == 0 {
        return inteiro.to_string();
    }
    format!(
        "{inteiro}{sep}{frac:0width$}",
        width = casas as usize
    )
}

/// Texto válido de `v` (escala até 2) com vírgula ou ponto como separador decimal.
pub fn texto_valido(valor: Decimal, sep: char) -> String {
    let mut s = valor.to_string();
    if sep != '.' {
        s = s.replace('.', &sep.to_string());
    }
    s
}

/// Textos numéricos malformados que `parse_campo_formulario(texto, max_casas)` deve rejeitar:
/// múltiplos separadores, caracteres inválidos, negativos, casas excedentes e acima do limite.
pub fn texto_malformado(max_casas: u32) -> impl Strategy<Value = String> {
    let sep = prop_oneof![Just('.'), Just(',')];

    // Múltiplos separadores (milhar + decimal, ou repetidos).
    let multiplos = (1u32..=999, 0u32..=999, 0u32..=999, sep.clone(), sep.clone())
        .prop_map(|(a, b, c, s1, s2)| format!("{a}{s1}{b:03}{s2}{c:03}"));
    let milhar_e_decimal = (1u32..=999, 0u32..=999, 0u32..=99).prop_map(|(a, b, c)| {
        format!("{a}.{b:03},{c:02}")
    });

    // Caracteres inválidos inseridos em um número.
    let invalidos = (
        0u32..=9999,
        proptest::sample::select(vec![
            'a', 'x', 'e', 'R', '$', '%', '#', '@', '!', '+', '*', '/', ';', '_', '\'',
        ]),
        0u32..=2,
    )
        .prop_map(|(n, c, pos)| {
            let base = n.to_string();
            match pos {
                0 => format!("{c}{base}"),
                1 => format!("{base}{c}"),
                _ => format!("{base}{c}{base}"),
            }
        });
    let apenas_letras = "[A-Za-z]{1,8}";
    let prefixo_moeda = (1u32..=9999).prop_map(|n| format!("R$ {n}"));

    // Negativos (valor diferente de zero).
    let negativos = (1i64..=MAX_CENTAVOS, sep.clone())
        .prop_map(|(c, s)| format!("-{}", texto_valido(Decimal::new(c, 2), s)));

    // Casas decimais acima de `max_casas`.
    let excedentes = (0u64..=999_999, 1u32..=3, any::<u64>(), sep.clone()).prop_map(
        move |(inteiro, extra, frac, s)| {
            let casas = max_casas + extra;
            // Garante o último dígito diferente de zero para não ser "normalizável".
            let modulo = 10u64.pow(casas.min(18));
            let frac = (frac % modulo) / 10 * 10 + 1;
            texto_decimal(inteiro, casas.min(18), frac, s)
        },
    );

    // Acima do limite 999.999.999,99.
    let acima_limite = (1_000_000_000u64..=9_999_999_999_999, 0u64..=99, sep)
        .prop_map(|(inteiro, frac, s)| texto_decimal(inteiro, 2, frac, s));

    prop_oneof![
        multiplos,
        milhar_e_decimal,
        invalidos,
        apenas_letras.prop_map(String::from),
        prefixo_moeda,
        negativos,
        excedentes,
        acima_limite,
    ]
}

/// Malformados para campos monetários (máx. 2 casas).
pub fn texto_malformado_monetario() -> impl Strategy<Value = String> {
    texto_malformado(2)
}

/// Malformados para quantidade (máx. 8 casas).
pub fn texto_malformado_quantidade() -> impl Strategy<Value = String> {
    texto_malformado(8)
}
