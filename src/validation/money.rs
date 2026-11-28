//! Parser_Numerico e Formatador_Monetario.

use rust_decimal::{Decimal, RoundingStrategy};
use std::str::FromStr;

/// Casas decimais máximas de valores monetários.
pub const CASAS_MONETARIAS: u32 = 2;
/// Casas decimais máximas da quantidade.
pub const CASAS_QUANTIDADE: u32 = 8;
/// Dígitos inteiros máximos da quantidade.
pub const INTEIROS_QUANTIDADE: usize = 12;
/// Dígitos inteiros máximos de valores monetários.
pub const INTEIROS_MONETARIOS: usize = 9;

/// Motivo da rejeição de um texto numérico.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroParse {
    Vazio,
    FormatoInvalido,
    MultiplosSeparadores,
    CasasDecimaisExcedidas,
    Negativo,
    ForaDaFaixa,
    /// Quantidade com mais de 12 dígitos inteiros ou 8 casas decimais.
    QuantidadeForaDosLimites,
}

impl ErroParse {
    /// Mensagem em português do Brasil.
    pub fn mensagem(&self) -> &'static str {
        match self {
            ErroParse::Vazio => "O campo é obrigatório.",
            ErroParse::FormatoInvalido => {
                "Informe um número válido, usando apenas dígitos e um separador decimal."
            }
            ErroParse::MultiplosSeparadores => {
                "Use apenas um separador decimal (vírgula ou ponto)."
            }
            ErroParse::CasasDecimaisExcedidas => "O número de casas decimais excede o permitido.",
            ErroParse::Negativo => "O valor não pode ser negativo.",
            ErroParse::ForaDaFaixa => "O valor está fora da faixa permitida (0 a 999.999.999,99).",
            ErroParse::QuantidadeForaDosLimites => {
                "A quantidade deve ter no máximo 12 dígitos inteiros e 8 casas decimais."
            }
        }
    }
}

impl std::fmt::Display for ErroParse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.mensagem())
    }
}

impl std::error::Error for ErroParse {}

/// Interpreta um campo de formulário monetário: vírgula ou ponto como único
/// separador decimal, sem separador de milhar nem prefixo "R$".
/// Faixa aceita: [0, 999_999_999.99], com até `max_casas` casas decimais.
pub fn parse_campo_formulario(texto: &str, max_casas: u32) -> Result<Decimal, ErroParse> {
    let (inteiros, fracao) = separar(texto)?;
    if fracao.len() > max_casas as usize {
        return Err(ErroParse::CasasDecimaisExcedidas);
    }
    if inteiros.len() > INTEIROS_MONETARIOS {
        return Err(ErroParse::ForaDaFaixa);
    }
    montar(inteiros, fracao)
}

/// Interpreta a quantidade: até 12 dígitos inteiros e 8 casas decimais.
pub fn parse_quantidade(texto: &str) -> Result<Decimal, ErroParse> {
    let (inteiros, fracao) = separar(texto)?;
    if inteiros.len() > INTEIROS_QUANTIDADE || fracao.len() > CASAS_QUANTIDADE as usize {
        return Err(ErroParse::QuantidadeForaDosLimites);
    }
    montar(inteiros, fracao)
}

/// Valida o formato e devolve (parte inteira, parte fracionária), sem zeros à esquerda removidos.
fn separar(texto: &str) -> Result<(&str, &str), ErroParse> {
    let t = texto.trim();
    if t.is_empty() {
        return Err(ErroParse::Vazio);
    }
    if t.starts_with('-') {
        return Err(ErroParse::Negativo);
    }
    let separadores = t.chars().filter(|c| *c == ',' || *c == '.').count();
    if separadores > 1 {
        return Err(ErroParse::MultiplosSeparadores);
    }
    if !t
        .chars()
        .all(|c| c.is_ascii_digit() || c == ',' || c == '.')
    {
        return Err(ErroParse::FormatoInvalido);
    }
    let (inteiros, fracao) = match t.find([',', '.']) {
        Some(i) => (&t[..i], &t[i + 1..]),
        None => (t, ""),
    };
    // Exige ao menos um dígito de cada lado do separador, quando ele existe.
    if inteiros.is_empty() || (t.len() > inteiros.len() && fracao.is_empty()) {
        return Err(ErroParse::FormatoInvalido);
    }
    Ok((inteiros, fracao))
}

fn montar(inteiros: &str, fracao: &str) -> Result<Decimal, ErroParse> {
    let normalizado = if fracao.is_empty() {
        inteiros.to_string()
    } else {
        format!("{inteiros}.{fracao}")
    };
    Decimal::from_str(&normalizado).map_err(|_| ErroParse::ForaDaFaixa)
}

/// Formata como "R$ 1.234,56" (2 casas, meio para cima).
pub fn formatar_monetario(valor: Decimal) -> String {
    let arred = valor.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    let negativo = arred.is_sign_negative() && !arred.is_zero();
    let texto = format!("{:.2}", arred.abs());
    let (inteiros, centavos) = texto.split_once('.').unwrap_or((&texto, "00"));
    let mut agrupado = String::new();
    for (i, c) in inteiros.chars().enumerate() {
        if i > 0 && (inteiros.len() - i) % 3 == 0 {
            agrupado.push('.');
        }
        agrupado.push(c);
    }
    let sinal = if negativo { "-" } else { "" };
    format!("R$ {sinal}{agrupado},{centavos}")
}

/// Interpreta texto no formato de `formatar_monetario`: prefixo "R$ ",
/// ponto de milhar e vírgula decimal com 2 casas.
pub fn parse_formatado(texto: &str) -> Result<Decimal, ErroParse> {
    let t = texto.trim();
    if t.is_empty() {
        return Err(ErroParse::Vazio);
    }
    let corpo = t.strip_prefix("R$ ").ok_or(ErroParse::FormatoInvalido)?;
    let (inteiros, centavos) = corpo.split_once(',').ok_or(ErroParse::FormatoInvalido)?;
    if centavos.len() != 2 || !centavos.chars().all(|c| c.is_ascii_digit()) {
        return Err(ErroParse::FormatoInvalido);
    }
    let grupos: Vec<&str> = inteiros.split('.').collect();
    let valido = grupos
        .iter()
        .all(|g| !g.is_empty() && g.chars().all(|c| c.is_ascii_digit()))
        && grupos[0].len() <= 3
        && grupos[1..].iter().all(|g| g.len() == 3);
    if !valido {
        return Err(ErroParse::FormatoInvalido);
    }
    let digitos: String = grupos.concat();
    if digitos.len() > INTEIROS_MONETARIOS {
        return Err(ErroParse::ForaDaFaixa);
    }
    montar(&digitos, centavos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros_free::d;

    // Atalho local, sem depender de crate de macros.
    mod rust_decimal_macros_free {
        use rust_decimal::Decimal;
        use std::str::FromStr;
        pub fn d(s: &str) -> Decimal {
            Decimal::from_str(s).unwrap()
        }
    }

    #[test]
    fn campo_aceita_virgula_e_ponto() {
        assert_eq!(parse_campo_formulario("1,5", 2), Ok(d("1.5")));
        assert_eq!(parse_campo_formulario(" 1.5 ", 2), Ok(d("1.5")));
        assert_eq!(parse_campo_formulario("10", 2), Ok(d("10")));
    }

    #[test]
    fn campo_rejeita_invalidos() {
        assert_eq!(parse_campo_formulario("  ", 2), Err(ErroParse::Vazio));
        assert_eq!(
            parse_campo_formulario("abc", 2),
            Err(ErroParse::FormatoInvalido)
        );
        assert_eq!(
            parse_campo_formulario("R$ 1", 2),
            Err(ErroParse::FormatoInvalido)
        );
        assert_eq!(
            parse_campo_formulario("1.234,56", 2),
            Err(ErroParse::MultiplosSeparadores)
        );
        assert_eq!(
            parse_campo_formulario("1,234", 2),
            Err(ErroParse::CasasDecimaisExcedidas)
        );
        assert_eq!(parse_campo_formulario("-1", 2), Err(ErroParse::Negativo));
        assert_eq!(
            parse_campo_formulario("1000000000", 2),
            Err(ErroParse::ForaDaFaixa)
        );
        assert_eq!(
            parse_campo_formulario("1,", 2),
            Err(ErroParse::FormatoInvalido)
        );
        assert_eq!(
            parse_campo_formulario(",5", 2),
            Err(ErroParse::FormatoInvalido)
        );
    }

    #[test]
    fn campo_aceita_limite_superior() {
        assert_eq!(
            parse_campo_formulario("999999999,99", 2),
            Ok(d("999999999.99"))
        );
    }

    #[test]
    fn quantidade_respeita_limites() {
        assert_eq!(
            parse_quantidade("123456789012,12345678"),
            Ok(d("123456789012.12345678"))
        );
        assert_eq!(
            parse_quantidade("1234567890123"),
            Err(ErroParse::QuantidadeForaDosLimites)
        );
        assert_eq!(
            parse_quantidade("1,123456789"),
            Err(ErroParse::QuantidadeForaDosLimites)
        );
        let msg = ErroParse::QuantidadeForaDosLimites.mensagem();
        assert!(msg.contains("12 dígitos inteiros") && msg.contains("8 casas decimais"));
    }

    #[test]
    fn formata_padrao_brasileiro() {
        assert_eq!(formatar_monetario(d("1234.56")), "R$ 1.234,56");
        assert_eq!(formatar_monetario(d("0")), "R$ 0,00");
        assert_eq!(formatar_monetario(d("999999999.99")), "R$ 999.999.999,99");
        assert_eq!(formatar_monetario(d("1.005")), "R$ 1,01");
        assert_eq!(formatar_monetario(d("0.5")), "R$ 0,50");
    }

    #[test]
    fn parse_formatado_round_trip() {
        for s in ["0", "0.05", "12.3", "1234.56", "999999999.99"] {
            let v = d(s);
            assert_eq!(parse_formatado(&formatar_monetario(v)), Ok(v.round_dp(2)));
        }
    }

    #[test]
    fn parse_formatado_rejeita_invalidos() {
        assert!(parse_formatado("1.234,56").is_err());
        assert!(parse_formatado("R$ 1234,56").is_err());
        assert!(parse_formatado("R$ 1.23,56").is_err());
        assert!(parse_formatado("R$ 1,5").is_err());
        assert!(parse_formatado("").is_err());
    }
}
