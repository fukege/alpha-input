
#[cxx::bridge]
mod ffi {

    struct Similarity {
        candidate: String,
        similarity: f32,
    }

    extern "Rust" {
        type PredictiveSimilarity;

        fn new_predictive_similarity(model_path: &str, tokenizer_path: &str, lmdb_path: &str, hidden_size: usize, optimization_level: i32, max_input_length: usize, inference_hardware: &str) -> Result<Box<PredictiveSimilarity>>;

        fn compute_similarities(self: &PredictiveSimilarity, input: &str, candidates: &[String]) -> Result<Vec<Similarity>>;
    }
}

use crate::predictive_similarity::PredictiveSimilarity as RustPredictiveSimilarity;


pub struct PredictiveSimilarity {
    inner: RustPredictiveSimilarity<f32>,
}

fn new_predictive_similarity(model_path: &str, tokenizer_path: &str, lmdb_path: &str, hidden_size: usize, optimization_level: i32, max_input_length: usize, inference_hardware: &str) -> Result<Box<PredictiveSimilarity>, anyhow::Error> {
    let inner = RustPredictiveSimilarity::new(model_path, tokenizer_path, lmdb_path, hidden_size, optimization_level, max_input_length, inference_hardware)?;
    Ok(Box::new(PredictiveSimilarity { inner }))
}

impl PredictiveSimilarity {
    fn compute_similarities(&self, input: &str, candidates: &[String]) -> Result<Vec<ffi::Similarity>, anyhow::Error> {
        let similarities = self.inner.compute_similarities(input, candidates)?;
        let mut result = Vec::new();
        for (candidate, similarity) in similarities {
            result.push(ffi::Similarity {
                candidate,
                similarity,
            });
        }
        Ok(result)
    }
}
