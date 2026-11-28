//! Leitura e validação das variáveis de ambiente.

use thiserror::Error;

/// Configuração da aplicação lida do ambiente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub port: u16,
}

/// Falhas de leitura da configuração. Interrompem a inicialização.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    #[error("variável de ambiente {0} ausente ou vazia")]
    VariavelAusente(&'static str),
    #[error("porta inválida: PORT deve ser um inteiro entre 1 e 65535")]
    PortaInvalida,
}

impl Config {
    /// Lê `DATABASE_URL`, `JWT_SECRET` e `PORT` do ambiente do processo.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|nome| std::env::var(nome).ok())
    }

    /// Variante com fonte de variáveis injetável (usada em testes).
    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let obter = |nome: &'static str| -> Result<String, ConfigError> {
            match lookup(nome) {
                Some(v) if !v.trim().is_empty() => Ok(v),
                _ => Err(ConfigError::VariavelAusente(nome)),
            }
        };

        let database_url = obter("DATABASE_URL")?;
        let jwt_secret = obter("JWT_SECRET")?;
        let port_txt = obter("PORT")?;
        let port = parse_porta(&port_txt)?;

        Ok(Self {
            database_url,
            jwt_secret,
            port,
        })
    }
}

fn parse_porta(texto: &str) -> Result<u16, ConfigError> {
    match texto.trim().parse::<u16>() {
        Ok(p) if p >= 1 => Ok(p),
        _ => Err(ConfigError::PortaInvalida),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(pares: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let mapa: HashMap<String, String> = pares
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|n| mapa.get(n).cloned())
    }

    #[test]
    fn le_os_tres_valores() {
        let c = cfg(&[("DATABASE_URL", "postgres://x"), ("JWT_SECRET", "s"), ("PORT", "8080")])
            .unwrap();
        assert_eq!(c.database_url, "postgres://x");
        assert_eq!(c.jwt_secret, "s");
        assert_eq!(c.port, 8080);
    }

    #[test]
    fn variavel_ausente_ou_vazia_identifica_o_nome() {
        assert_eq!(
            cfg(&[("JWT_SECRET", "s"), ("PORT", "80")]),
            Err(ConfigError::VariavelAusente("DATABASE_URL"))
        );
        assert_eq!(
            cfg(&[("DATABASE_URL", "u"), ("JWT_SECRET", ""), ("PORT", "80")]),
            Err(ConfigError::VariavelAusente("JWT_SECRET"))
        );
        assert_eq!(
            cfg(&[("DATABASE_URL", "u"), ("JWT_SECRET", "s")]),
            Err(ConfigError::VariavelAusente("PORT"))
        );
    }

    #[test]
    fn porta_invalida() {
        for p in ["0", "65536", "-1", "abc", "80.5", "99999999999"] {
            assert_eq!(
                cfg(&[("DATABASE_URL", "u"), ("JWT_SECRET", "s"), ("PORT", p)]),
                Err(ConfigError::PortaInvalida),
                "porta {p}"
            );
        }
    }

    // Serializa o acesso às variáveis de ambiente (estado global do processo).
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn com_env<R>(vars: &[(&str, Option<&str>)], f: impl FnOnce() -> R) -> R {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for (k, v) in vars {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        let r = f();
        for (k, _) in vars {
            std::env::remove_var(k);
        }
        r
    }

    fn env3<'a>(
        d: Option<&'a str>,
        j: Option<&'a str>,
        p: Option<&'a str>,
    ) -> [(&'static str, Option<&'a str>); 3] {
        [("DATABASE_URL", d), ("JWT_SECRET", j), ("PORT", p)]
    }

    #[test]
    fn from_env_le_variaveis_validas() {
        let v = env3(Some("postgres://x"), Some("segredo"), Some("3000"));
        let c = com_env(&v, Config::from_env).unwrap();
        assert_eq!(c.database_url, "postgres://x");
        assert_eq!(c.jwt_secret, "segredo");
        assert_eq!(c.port, 3000);
    }

    #[test]
    fn from_env_variavel_ausente_ou_vazia_cita_o_nome() {
        let casos = [
            (env3(None, Some("s"), Some("80")), "DATABASE_URL"),
            (env3(Some("u"), None, Some("80")), "JWT_SECRET"),
            (env3(Some("u"), Some("s"), None), "PORT"),
            (env3(Some(""), Some("s"), Some("80")), "DATABASE_URL"),
            (env3(Some("u"), Some(""), Some("80")), "JWT_SECRET"),
            (env3(Some("u"), Some("s"), Some("")), "PORT"),
        ];
        for (vars, nome) in casos {
            let err = com_env(&vars, Config::from_env).unwrap_err();
            assert_eq!(err, ConfigError::VariavelAusente(nome));
            assert!(err.to_string().contains(nome), "mensagem sem {nome}");
        }
    }

    #[test]
    fn from_env_porta_invalida() {
        for p in ["0", "70000", "abc"] {
            let v = env3(Some("u"), Some("s"), Some(p));
            assert_eq!(
                com_env(&v, Config::from_env),
                Err(ConfigError::PortaInvalida),
                "porta {p}"
            );
        }
    }

    #[test]
    fn portas_limite_validas() {
        for (p, esperado) in [("1", 1u16), ("65535", 65535u16)] {
            let c = cfg(&[("DATABASE_URL", "u"), ("JWT_SECRET", "s"), ("PORT", p)]).unwrap();
            assert_eq!(c.port, esperado);
        }
    }
}
