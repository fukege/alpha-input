use crate::model::Model;
use ndarray::{Array, Array2, Axis, CowArray};
use num_traits::FromPrimitive;
use onnxruntime::TypeToTensorElementDataType;
use ort::{
    environment::Environment,
    session::{Session, builder::SessionBuilder, builder::GraphOptimizationLevel},
    value::Value,
    Error as OrtError,
};
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};
use tokenizers::Tokenizer;
use thiserror::Error;
use tracing::{info, debug, instrument, trace};

/// General model implementation using ONNX Runtime
pub struct General<T> {
    session: Mutex<Session>,
    tokenizer: Tokenizer,
    max_input_length: usize,
    _phantom: PhantomData<T>,
}

#[derive(Error, Debug)]
pub enum GeneralError {
    #[error("Tokenization error: {0}")]
    Tokenization(String),
    #[error("Empty sequence")]
    EmptySequence,
    #[error("Array creation error: {0}")]
    ArrayCreation(String),
    #[error("Value creation error: {0}")]
    ValueCreation(OrtError),
    #[error("Inference error: {0}")]
    Inference(OrtError),
    #[error("Tensor extraction error: {0}")]
    TensorExtraction(OrtError),
    #[error("Unexpected output shape: {0:?}")]
    UnexpectedShape(Vec<usize>),
    #[error("Reshape error: {0}")]
    Reshape(String),
    #[error("Model file does not exist: {0}")]
    ModelFileNotFound(String),
    #[error("Environment creation error: {0}")]
    EnvironmentCreation(OrtError),
    #[error("Session builder error: {0}")]
    SessionBuilder(OrtError),
    #[error("Model loading error: {0}")]
    ModelLoading(OrtError),
    #[error("Tokenizer file does not exist: {0}")]
    TokenizerFileNotFound(String),
    #[error("Tokenizer loading error: {0}")]
    TokenizerLoading(String),
    #[error("Tokenizer error: {0}")]
    Tokenizer(String),
    #[error("Invalid optimization level: {0}")]
    InvalidOptimizationLevel(i32),
    #[error("Input exceeds maximum length: {0} tokens (max: {1})")]
    InputTooLong(usize, usize),
    #[error("Session lock error: {0}")]
    SessionLock(String),
}

impl<T: TypeToTensorElementDataType + Clone + FromPrimitive> Model<T>
    for General<T>
{
    type Error = GeneralError;
    #[instrument(skip(self), fields(input_text = input))]
    fn get_predict_vector(&self, input: &str) -> Result<Array2<T>, Self::Error> {
        debug!("Getting prediction vector for input: '{}'", input);
        // Prepare input
        let encoding = self
            .tokenizer
            .encode(input, true)
            .map_err(|e| {
                debug!("Tokenization error for input '{}': {}", input, e);
                GeneralError::Tokenization(e.to_string())
            })?;
        trace!("Input tokenized. IDs: {:?}", encoding.get_ids());

        let token_count = encoding.get_ids().len();
        debug!("Token count: {}. Max input length: {}.", token_count, self.max_input_length);
        if token_count > self.max_input_length {
            info!("Input too long: {} tokens (max: {}).", token_count, self.max_input_length);
            return Err(GeneralError::InputTooLong(token_count, self.max_input_length));
        }

        let input_ids: Vec<i64> = encoding.get_ids().iter().map(|&x| x as i64).collect();
        let attention_mask: Vec<i64> = encoding.get_attention_mask().iter().map(|&x| x as i64).collect();
        let input_ids_len = input_ids.len();
        let attention_mask_len = attention_mask.len();

        let seq_length = attention_mask.iter().filter(|&&x| x == 1).count();
        debug!("Sequence length: {}.", seq_length);
        if seq_length == 0 {
            info!("Empty sequence after tokenization.");
            return Err(GeneralError::EmptySequence);
        }

        // Lock session for mutable access
        let mut session = self.session.lock().map_err(|e| {
            debug!("Failed to lock session: {}", e);
            GeneralError::SessionLock(format!("{}", e))
        })?;
        
        // Convert arrays to Vec and create Value using from_array
        let input_ids_vec: Vec<i64> = input_ids;
        let attention_mask_vec: Vec<i64> = attention_mask;
        
        // Create Value using from_array with shape and data
        let input_ids_value = Value::from_array(([1, input_ids_len], input_ids_vec))
            .map_err(|e| {
                debug!("Failed to create input_ids value: {}", e);
                GeneralError::ValueCreation(e)
            })?;
        let attention_mask_value = Value::from_array(([1, attention_mask_len], attention_mask_vec))
            .map_err(|e| {
                debug!("Failed to create attention_mask value: {}", e);
                GeneralError::ValueCreation(e)
            })?;
        
        let inputs = [
            input_ids_value.into(),
            attention_mask_value.into(),
        ];
        debug!("Input tensors created.");

        // Run inference and obtain a view of the output tensor without copying.
        debug!("Running ONNX inference...");
        let outputs = session.run(inputs).map_err(|e| {
            debug!("Inference error: {}", e);
            GeneralError::Inference(e)
        })?;
        debug!("Inference completed.");
        let last_hidden_state = outputs[0].try_extract_tensor::<f32>()
            .map_err(|e| {
                debug!("Tensor extraction error: {}", e);
                GeneralError::TensorExtraction(e)
            })?;
        let (shape, data) = last_hidden_state;
        let shape_slice: Vec<usize> = shape.iter().map(|&d| d as usize).collect();
        let last_hidden_state_view = ndarray::ArrayView::from_shape(shape_slice.as_slice(), data)
            .map_err(|e| {
                debug!("Failed to create array view: {}", e);
                GeneralError::TensorExtraction(OrtError::from(Box::new(e) as Box<dyn std::error::Error + Send + Sync>))
            })?;
        trace!("Last hidden state extracted. Shape: {:?}", last_hidden_state_view.shape());

        // The shape is typically (batch_size, sequence_length, hidden_size).
        let shape = last_hidden_state_view.shape();
        debug!("Output tensor shape: {:?}", shape);
        if shape.len() != 3 {
            info!("Unexpected output shape: {:?}", shape);
            return Err(GeneralError::UnexpectedShape(shape.to_vec()));
        }

        // Directly convert the f32 view to an owned ArrayD<T> using `mapv`.
        // This avoids intermediate Vec allocations and is more efficient.
        let hidden_state_t = last_hidden_state_view.mapv(|val| T::from_f32(val).unwrap());

        // Reshape to 2D: (batch_size * sequence_length, hidden_size)
        let array = hidden_state_t
            .into_shape((shape[0] * shape[1], shape[2]))
            .map_err(|e| {
                debug!("Reshape error: {}", e);
                GeneralError::Reshape(e.to_string())
            })?;
        trace!("Reshaped array shape: {:?}", array.shape());

        // Extract the embedding for the last token.
        let last_token_vec = array.row(seq_length - 1).to_owned().insert_axis(Axis(0));
        debug!("Extracted last token vector. Shape: {:?}", last_token_vec.shape());

        Ok(last_token_vec)
    }

    fn tokenizer(&self) -> &Tokenizer {
        &self.tokenizer
    }
}

impl<T: TypeToTensorElementDataType + Clone + FromPrimitive> General<T> {
    #[instrument(skip_all, fields(model_path = model_path, tokenizer_path = tokenizer_path))]
    pub fn new(model_path: &str, tokenizer_path: &str, optimization_level: i32, max_input_length: usize, inference_hardware: &str) -> Result<Self, GeneralError> {
        info!("Initializing General model with optimization_level: {}, max_input_length: {}, inference_hardware: {}", optimization_level, max_input_length, inference_hardware);
        let session = Self::load_session(model_path, optimization_level, inference_hardware)?;
        info!("ONNX Runtime session loaded.");
        let tokenizer = Self::load_tokenizer(tokenizer_path)?;
        info!("Tokenizer loaded.");

        Ok(Self {
            session: Mutex::new(session),
            tokenizer,
            max_input_length,
            _phantom: PhantomData,
        })
    }

    // Helper to load ONNX session
    #[instrument(skip_all, fields(model_path = model_path))]
    fn load_session(model_path: &str, optimization_level: i32, _inference_hardware: &str) -> Result<Session, GeneralError> {
        info!("Loading model from: {}", model_path);
        if !std::path::Path::new(model_path).exists() {
            info!("Model file not found: {}", model_path);
            return Err(GeneralError::ModelFileNotFound(model_path.to_string()));
        }

        // Create ONNX Runtime environment and build a session
        debug!("Creating ONNX Runtime environment.");
        // In ort 2.0, Environment is managed internally by SessionBuilder
        debug!("Environment created. Building session...");
        let mut builder = SessionBuilder::new().map_err(GeneralError::SessionBuilder)?;
        let opt_level = match optimization_level {
            0 => GraphOptimizationLevel::Disable,
            1 => GraphOptimizationLevel::Level1,
            2 => GraphOptimizationLevel::Level2,
            3 => GraphOptimizationLevel::Level3,
            _ => {
                info!("Invalid optimization level: {}", optimization_level);
                return Err(GeneralError::InvalidOptimizationLevel(optimization_level));
            }
        };
        debug!("Setting optimization level to: {:?}", opt_level);
        builder = builder.with_optimization_level(opt_level).map_err(GeneralError::SessionBuilder)?;
    
        #[cfg(feature = "cuda")]
        if inference_hardware == "cuda" {
            builder = builder.with_execution_providers(vec![ort::execution_providers::CUDAExecutionProvider::default()])
                .map_err(GeneralError::SessionBuilder)?;
        }

        let session = builder.commit_from_file(model_path).map_err(GeneralError::ModelLoading)?;
        debug!("Model loaded into session.");

        // Print model input names for debugging
        let inputs = session.inputs();
        for input in inputs {
            debug!("Model input name: {:?}", input.name());
        }
        info!("Session loaded successfully.");
        Ok(session)
    }

    // Helper to load tokenizer
    #[instrument(skip_all, fields(tokenizer_path = tokenizer_path))]
    fn load_tokenizer(tokenizer_path: &str) -> Result<Tokenizer, GeneralError> {
        info!("Loading tokenizer from: {}", tokenizer_path);
        if !std::path::Path::new(tokenizer_path).exists() {
            info!("Tokenizer file not found: {}", tokenizer_path);
            return Err(GeneralError::TokenizerFileNotFound(tokenizer_path.to_string()));
        }
        let tokenizer = Tokenizer::from_file(tokenizer_path)
            .map_err(|e| {
                info!("Tokenizer loading error: {}", e);
                GeneralError::TokenizerLoading(e.to_string())
            })?;
        info!("Tokenizer loaded successfully.");
        Ok(tokenizer)
    }
}
