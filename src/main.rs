use std::sync::Arc;

use rustyield::app::{criar_router, AppState};
use rustyield::config::Config;
use rustyield::repository::{criar_pool, executar_migracoes, RepositorioPg};

#[tokio::main]
async fn main() {
    // Carrega o .env se existir; variaveis ja definidas no ambiente tem precedencia.
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // Falha de configuração encerra o processo antes de abrir a porta.
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Erro de configuração: {e}");
            std::process::exit(1);
        }
    };

    let pool = match criar_pool(&config.database_url).await {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Erro ao conectar ao banco de dados: {e}");
            std::process::exit(1);
        }
    };

    if let Err(e) = executar_migracoes(&pool).await {
        eprintln!("Erro ao executar as migrações: {e}");
        std::process::exit(1);
    }

    let porta = config.port;
    let state = AppState::new(Arc::new(RepositorioPg::new(pool)), config);
    let router = criar_router(state);

    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", porta)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Erro ao abrir a porta {porta}: {e}");
            std::process::exit(1);
        }
    };

    tracing::info!(porta, "RustYield escutando");
    if let Err(e) = axum::serve(listener, router)
        .with_graceful_shutdown(sinal_de_desligamento())
        .await
    {
        eprintln!("Erro no servidor: {e}");
        std::process::exit(1);
    }
}

/// Resolve quando o processo recebe Ctrl+C ou, em Unix, SIGTERM.
async fn sinal_de_desligamento() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminar = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminar = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminar => {},
    }
    tracing::info!("Sinal de desligamento recebido; encerrando graciosamente");
}
