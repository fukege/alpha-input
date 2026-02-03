use ndarray::{Array1, Axis};
use crate::model::Model;
use crate::general::{General, GeneralError};
use crate::lmdb::EmbeddingDb;
use std::marker::PhantomData;
use onnxruntime::TypeToTensorElementDataType;
use ort::tensor::TensorDataToType;
use num_traits::FromPrimitive;
use ndarray::ShapeError;
use thiserror::Error;
use tracing::{info, debug, instrument};
use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Error, Debug)]
pub enum PredictiveError {
    #[error("Model error: {0}")]
    Model(GeneralError),
    #[error("Database error: {0}")]
    Database(#[from] anyhow::Error),
    #[error("NDArray error: {0}")]
    NDArray(ShapeError),
    #[error("Candidate not found in DB: {0}")]
    CandidateNotFound(String),
    #[error("Could not read model config: {0}")]
    ConfigError(String),
}

#[derive(Deserialize)]
struct ModelConfig {
    hidden_size: usize,
}

pub struct PredictiveSimilarity<T> {
    model: Box<dyn Model<T, Error = GeneralError>>,
    embedding_db: EmbeddingDb,
    _phantom: PhantomData<T>,
}

impl<T> PredictiveSimilarity<T>
where
    T: TypeToTensorElementDataType + Clone + Into<f32> + TensorDataToType + FromPrimitive + 'static,
{
    pub fn new(
        model_path: &str,
        tokenizer_path: &str,
        lmdb_path: &str,
        hidden_size: usize,
        optimization_level: i32,
        max_input_length: usize,
        inference_hardware: &str,
    ) -> Result<Self, PredictiveError> {
        info!("Initializing PredictiveSimilarity with model_path: {}, tokenizer_path: {}, lmdb_path: {}", model_path, tokenizer_path, lmdb_path);

        let model = General::new(model_path, tokenizer_path, optimization_level, max_input_length, inference_hardware).map_err(PredictiveError::Model)?;
        info!("Model initialized successfully.");

        let embedding_db = EmbeddingDb::new(lmdb_path, hidden_size)?;
        info!("LMDB manager initialized successfully.");

        Ok(Self {
            model: Box::new(model),
            embedding_db,
            _phantom: PhantomData,
        })
    }

    #[instrument(skip(self, candidates), fields(input_text = input))]
    pub fn compute_similarities(
        &self,
        input: &str,
        candidates: &[String],
    ) -> Result<Vec<(String, f32)>, PredictiveError> {
        debug!("Computing similarities for input: {} with {} candidates.", input, candidates.len());
        let target_vec_t = self.model.get_predict_vector(input).map_err(PredictiveError::Model)?;
        let target_vec: Array1<f32> = target_vec_t.row(0).mapv(|x| x.into());
        let target_norm = target_vec.dot(&target_vec).sqrt();
        debug!("Target vector and norm computed.");

        let mut candidate_embs = Vec::with_capacity(candidates.len());
        let tokenizer = self.model.tokenizer();

        for cand in candidates {
            debug!("Getting embedding for candidate: {}", cand);

            let encoding = tokenizer.encode(cand.as_str(), false)
                .map_err(|e| PredictiveError::Model(GeneralError::Tokenizer(e.to_string())))?;

            let token_id = match encoding.get_ids().get(0) {
                Some(&id) => id,
                None => return Err(PredictiveError::CandidateNotFound(cand.to_string())),
            };

            let emb_option = self.embedding_db.get_token_embedding(token_id)?;
            let emb = emb_option.ok_or_else(|| PredictiveError::CandidateNotFound(cand.to_string()))?;
            candidate_embs.push(emb);
        }
        let stacked_embs = ndarray::stack(
            Axis(0),
            &candidate_embs.iter().map(|e| e.view()).collect::<Vec<_>>(),
        ).map_err(PredictiveError::NDArray)?;
        debug!("Candidate embeddings stacked.");

        let dots = stacked_embs.dot(&target_vec);
        debug!("Dot products computed.");

        let candidate_norms = stacked_embs.map_axis(Axis(1), |row| row.dot(&row).sqrt());
        debug!("Candidate norms computed.");

        let combined_norms = candidate_norms * target_norm;
        debug!("Combined norms computed.");

        let sims = dots / combined_norms;
        debug!("Similarities computed.");

        let mut similarities = Vec::with_capacity(candidates.len());
        for (i, cand) in candidates.iter().enumerate() {
            let sim = sims[i];
            similarities.push((cand.clone(), sim));
            debug!("Candidate: {}, Similarity: {}", cand, sim);
        }

        Ok(similarities)
    }
}
