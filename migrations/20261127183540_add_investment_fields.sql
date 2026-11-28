-- Evolui `ativos` com os dados completos de investimento.
--
-- Atomicidade (Requirement 4.4): o `sqlx migrate run` executa cada arquivo de
-- migração dentro de uma única transação. Qualquer falha (ex.: nomes duplicados
-- por usuário já existentes) provoca ROLLBACK de tudo, preserva os dados
-- existentes e encerra o comando com código de saída diferente de zero.
-- Por isso não há BEGIN/COMMIT explícitos aqui (um COMMIT explícito
-- encerraria a transação do sqlx antes do registro da migração).

-- O valor unitário da base de referência passa a ser o valor atual, que pode
-- ser indisponível (NULL).
ALTER TABLE ativos RENAME COLUMN valor_unitario TO valor_atual;
ALTER TABLE ativos ALTER COLUMN valor_atual DROP NOT NULL;

-- 1) Adiciona as colunas sem NOT NULL para permitir o preenchimento por linha.
ALTER TABLE ativos
    ADD COLUMN tipo           TEXT,
    ADD COLUMN quantidade     NUMERIC(20,8),
    ADD COLUMN preco_medio    NUMERIC(14,2),
    ADD COLUMN data_aquisicao DATE,
    ADD COLUMN criado_em      TIMESTAMPTZ,
    ADD COLUMN atualizado_em  TIMESTAMPTZ;

-- 2) Valores padrão para os ativos existentes (Requirement 4.3).
UPDATE ativos
SET tipo           = 'Outro',
    quantidade     = 1,
    preco_medio    = valor_atual,
    data_aquisicao = CURRENT_DATE,
    criado_em      = NOW(),
    atualizado_em  = NOW();

-- 3) Restrições definitivas e padrões para novas linhas.
ALTER TABLE ativos
    ALTER COLUMN tipo           SET NOT NULL,
    ALTER COLUMN quantidade     SET NOT NULL,
    ALTER COLUMN preco_medio    SET NOT NULL,
    ALTER COLUMN data_aquisicao SET NOT NULL,
    ALTER COLUMN criado_em      SET NOT NULL,
    ALTER COLUMN atualizado_em  SET NOT NULL,
    ALTER COLUMN criado_em      SET DEFAULT NOW(),
    ALTER COLUMN atualizado_em  SET DEFAULT NOW(),
    ADD CONSTRAINT ativos_tipo_check
        CHECK (tipo IN ('Acao', 'FII', 'RendaFixa', 'Cripto', 'ETF', 'Outro'));

-- 4) Nome normalizado (trim + minúsculas) e unicidade por usuário
--    (Requirements 4.7 e 4.8: o mesmo nome é permitido para usuários diferentes).
ALTER TABLE ativos
    ADD COLUMN nome_normalizado TEXT GENERATED ALWAYS AS (LOWER(TRIM(nome))) STORED;

ALTER TABLE ativos
    ADD CONSTRAINT ativos_user_id_nome_normalizado_key
        UNIQUE (user_id, nome_normalizado);
