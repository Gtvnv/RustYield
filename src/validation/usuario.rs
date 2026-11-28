//! Validação de cadastro e login de usuário.

use crate::error::ErrosValidacao;
use crate::models::{LoginInput, NovoUsuarioInput};

pub const NOME_MIN: usize = 3;
pub const NOME_MAX: usize = 32;
pub const SENHA_MIN: usize = 8;
pub const SENHA_MAX: usize = 128;
pub const LOGIN_MAX: usize = 256;

/// Mensagem única para qualquer falha de login (não revela qual campo falhou).
pub const MENSAGEM_LOGIN_INVALIDO: &str = "Usuário ou senha inválidos";

/// Valida nome de usuário (3 a 32 caracteres) e senha (8 a 128 caracteres),
/// acumulando todos os erros.
pub fn validar_cadastro_usuario(input: &NovoUsuarioInput) -> Result<(), ErrosValidacao> {
    let mut erros = ErrosValidacao::novo();

    let tam_nome = input.nome_usuario.chars().count();
    if !(NOME_MIN..=NOME_MAX).contains(&tam_nome) {
        erros.adicionar(
            "nome_usuario",
            format!("O nome de usuário deve ter entre {NOME_MIN} e {NOME_MAX} caracteres"),
        );
    }

    let tam_senha = input.senha.chars().count();
    if !(SENHA_MIN..=SENHA_MAX).contains(&tam_senha) {
        erros.adicionar(
            "senha",
            format!("A senha deve ter entre {SENHA_MIN} e {SENHA_MAX} caracteres"),
        );
    }

    if erros.is_empty() {
        Ok(())
    } else {
        Err(erros)
    }
}

/// Valida login: usuário e senha não vazios e com no máximo 256 caracteres.
/// Toda falha usa a mesma mensagem.
pub fn validar_login(input: &LoginInput) -> Result<(), ErrosValidacao> {
    let mut erros = ErrosValidacao::novo();

    for (campo, valor) in [
        ("nome_usuario", &input.nome_usuario),
        ("senha", &input.senha),
    ] {
        let tam = valor.chars().count();
        if tam == 0 || tam > LOGIN_MAX {
            erros.adicionar(campo, MENSAGEM_LOGIN_INVALIDO);
        }
    }

    if erros.is_empty() {
        Ok(())
    } else {
        Err(erros)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cadastro(nome: &str, senha: &str) -> NovoUsuarioInput {
        NovoUsuarioInput {
            nome_usuario: nome.into(),
            senha: senha.into(),
            confirmacao_senha: senha.into(),
        }
    }

    fn login(nome: &str, senha: &str) -> LoginInput {
        LoginInput {
            nome_usuario: nome.into(),
            senha: senha.into(),
        }
    }

    #[test]
    fn cadastro_valido() {
        assert!(validar_cadastro_usuario(&cadastro("ana", "senha123")).is_ok());
        assert!(validar_cadastro_usuario(&cadastro(&"a".repeat(32), &"s".repeat(128))).is_ok());
    }

    #[test]
    fn cadastro_nome_curto_ou_longo() {
        for nome in ["ab", &"a".repeat(33)] {
            let e = validar_cadastro_usuario(&cadastro(nome, "senha123")).unwrap_err();
            assert_eq!(e.0.len(), 1);
            let m = e.mensagem_do_campo("nome_usuario").unwrap();
            assert!(m.contains('3') && m.contains("32"));
        }
    }

    #[test]
    fn cadastro_senha_curta_ou_longa() {
        for senha in ["1234567", &"s".repeat(129)] {
            let e = validar_cadastro_usuario(&cadastro("ana", senha)).unwrap_err();
            assert_eq!(e.0.len(), 1);
            let m = e.mensagem_do_campo("senha").unwrap();
            assert!(m.contains('8') && m.contains("128"));
        }
    }

    #[test]
    fn cadastro_acumula_erros() {
        let e = validar_cadastro_usuario(&cadastro("", "")).unwrap_err();
        assert_eq!(e.0.len(), 2);
    }

    #[test]
    fn login_valido() {
        assert!(validar_login(&login("ana", "x")).is_ok());
        assert!(validar_login(&login(&"a".repeat(256), &"b".repeat(256))).is_ok());
    }

    #[test]
    fn login_invalido_usa_mensagem_unica() {
        let e = validar_login(&login("", &"b".repeat(257))).unwrap_err();
        assert_eq!(e.0.len(), 2);
        assert!(e.0.iter().all(|x| x.mensagem == MENSAGEM_LOGIN_INVALIDO));

        let e = validar_login(&login("ana", "")).unwrap_err();
        assert_eq!(
            e.mensagem_do_campo("senha"),
            Some("Usuário ou senha inválidos")
        );
    }
}
