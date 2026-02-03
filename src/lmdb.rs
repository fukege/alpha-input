use anyhow::{Context, Result};
use bytemuck::cast_slice;
use heed::{
    byteorder::LittleEndian,
    types::{Bytes, U32},
    Database, Env, EnvOpenOptions,
};
use ndarray::Array1;
use std::path::Path;
use tracing::{debug, instrument};

/// 词向量数据库封装
pub struct EmbeddingDb {
    env: Env,
    // Key: u32 (小端序), Value: 原始字节切片 (之后转换为 f32)
    db: Database<U32<LittleEndian>, Bytes>,
    // 缓存向量维度，用于校验
    hidden_size: usize,
}

impl EmbeddingDb {
    /// 初始化并打开数据库
    ///
    /// path: LMDB 文件夹路径
    /// hidden_size: 模型的 hidden_size (例如 0.6B 可能是 896 或 1024，需手动指定或从 config 读取)
    #[instrument(skip(path))]
    pub fn new<P: AsRef<Path>>(path: P, hidden_size: usize) -> Result<Self> {
        let path_ref = path.as_ref();
        debug!("Opening LMDB environment at {:?}", path_ref);
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(10 * 1024 * 1024) // 这里的 map_size 读取时不需要很大，只要非0即可，LMDB会自动调整
                .max_dbs(1)
                .open(path_ref)
                .context("无法打开 LMDB 环境")?
        };

        // 打开默认数据库（未命名）
        let mut wtxn = env.write_txn().context("创建写事务以打开默认数据库")?;
        let db = env
            .create_database(&mut wtxn, None)
            .context("无法打开默认数据库")?;
        wtxn.commit().context("提交默认数据库初始化事务失败")?;

        Ok(Self {
            env,
            db,
            hidden_size,
        })
    }

    /// 获取 Token 对应的词向量
    ///
    /// 返回: Option<Array1<f32>>。如果 Token 存在返回向量，否则返回 None。
    #[instrument(skip(self))]
    pub fn get_token_embedding(&self, token_id: u32) -> Result<Option<Array1<f32>>> {
        debug!("Reading embedding for token_id {}", token_id);
        // 开启一个只读事务
        let rtxn = self.env.read_txn().context("创建只读事务失败")?;

        // 查询数据库
        match self.db.get(&rtxn, &token_id)? {
            Some(bytes) => {
                debug!("Embedding bytes length: {}", bytes.len());
                // 安全检查：字节长度是否符合 float32 的倍数
                if bytes.len() % 4 != 0 {
                    return Err(anyhow::anyhow!("数据损坏: 字节长度不是 4 的倍数"));
                }

                // 将字节转换为 f32 切片
                // 注意：这里需要考虑内存对齐，但从 LMDB 读出的通常可以直接 cast
                // 为了安全起见并拥有数据所有权，我们将数据拷贝到 Vec<f32>
                let float_slice: &[f32] = cast_slice(bytes);

                // 校验维度 (可选)
                if float_slice.len() != self.hidden_size {
                    // 如果维度不对，可以报警，或者忽略
                    // 这里为了演示，我们只在 debug 模式下打印警告
                    #[cfg(debug_assertions)]
                    eprintln!("警告: 期望维度 {}, 实际维度 {}", self.hidden_size, float_slice.len());
                }

                Ok(
                    Some(
                        Array1::from_vec(float_slice.to_vec())
                    )
                )
            },
            None => Ok(None),
        }
    }
}

