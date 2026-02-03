use anyhow::Result;
use ndarray::Array2;
use tokenizers::Tokenizer;

/// 通用文本向量模型接口，统一返回 anyhow::Result，便于向上传递错误上下文
pub trait Model<T> {
    /// 获取输入文本对应的向量
    fn get_predict_vector(&self, input: &str) -> Result<Array2<T>>;

    /// Get embedding vector for input text
    /// 
    /// # Arguments
    /// * `input` - The input text to generate embeddings for
    /// 
    /// # Returns
    /// A 2D array where the first dimension is batch size (usually 1) 
    /// and the second dimension is the embedding dimension
    fn get_predict_vector(&self, input: &str) -> Result<Array2<T>, Self::Error>;
    
    /// Get access to the tokenizer
    /// 
    /// # Returns
    /// Reference to the tokenizer used by this model
    fn tokenizer(&self) -> &Tokenizer;
}