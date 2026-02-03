use crate::model::Model;
use anyhow::{anyhow, bail, Context, Result};
use ndarray::{Array2, Axis};
use num_traits::FromPrimitive;
use onnxruntime::TypeToTensorElementDataType;
use ort::{
    session::{builder::GraphOptimizationLevel, builder::SessionBuilder, Session},
    value::Value,
};
use std::marker::PhantomData;
use std::sync::Mutex;
use tokenizers::Tokenizer;
use tracing::{debug, info, instrument, trace};

/// General model implementation using ONNX Runtime
pub struct General<T> {
    session: Mutex<Session>,
    tokenizer: Tokenizer,
    max_input_length: usize,
    _phantom: PhantomData<T>,
}

impl<T: TypeToTensorElementDataType + Clone + FromPrimitive> Model<T>
    for General<T>
{
    #[instrument(skip(self), fields(input_text = input))]
    fn get_predict_vector(&self, input: &str) -> Result<Array2<T>> {
        debug!("Getting prediction vector for input: '{}'", input);
        // Prepare input
        let encoding = self
            .tokenizer
            .encode(input, true)
            .map_err(|e| anyhow!(e.to_string()))
            .context("tokenize input text")?;
        trace!("Input tokenized. IDs: {:?}", encoding.get_ids());

        let token_count = encoding.get_ids().len();
        debug!("Token count: {}. Max input length: {}.", token_count, self.max_input_length);
        if token_count > self.max_input_length {
            info!("Input too long: {} tokens (max: {}).", token_count, self.max_input_length);
            bail!(
                "Input exceeds maximum length: {} tokens (max: {})",
                token_count,
                self.max_input_length
            );
        }

        let input_ids: Vec<i64> = encoding.get_ids().iter().map(|&x| x as i64).collect();
        let attention_mask: Vec<i64> = encoding.get_attention_mask().iter().map(|&x| x as i64).collect();
        let input_ids_len = input_ids.len();
        let attention_mask_len = attention_mask.len();

        let seq_length = attention_mask.iter().filter(|&&x| x == 1).count();
        debug!("Sequence length: {}.", seq_length);
        if seq_length == 0 {
            info!("Empty sequence after tokenization.");
            bail!("Empty sequence after tokenization");
        }

        // Lock session for mutable access
        let mut session = self
            .session
            .lock()
            .map_err(|e| anyhow!("Failed to lock session: {e}"))?;
        
        // Convert arrays to Vec and create Value using from_array
        let input_ids_vec: Vec<i64> = input_ids;
        let attention_mask_vec: Vec<i64> = attention_mask;
        
        // Create Value using from_array with shape and data
        let input_ids_value = Value::from_array(([1, input_ids_len], input_ids_vec))
            .context("create input_ids value")?;
        let attention_mask_value = Value::from_array(([1, attention_mask_len], attention_mask_vec))
            .context("create attention_mask value")?;
        
        let inputs = [
            input_ids_value.into(),
            attention_mask_value.into(),
        ];
        debug!("Input tensors created.");

        // Run inference and obtain a view of the output tensor without copying.
        debug!("Running ONNX inference...");
        let outputs = session.run(inputs).context("run ONNX inference")?;
        debug!("Inference completed.");
        let last_hidden_state = outputs[0]
            .try_extract_tensor::<f32>()
            .context("extract output tensor")?;
        let (shape, data) = last_hidden_state;
        let shape_slice: Vec<usize> = shape.iter().map(|&d| d as usize).collect();
        let last_hidden_state_view = ndarray::ArrayView::from_shape(shape_slice.as_slice(), data)
            .context("create array view from output tensor")?;
        trace!("Last hidden state extracted. Shape: {:?}", last_hidden_state_view.shape());

        // The shape is typically (batch_size, sequence_length, hidden_size).
        let shape = last_hidden_state_view.shape();
        debug!("Output tensor shape: {:?}", shape);
        if shape.len() != 3 {
            info!("Unexpected output shape: {:?}", shape);
            bail!("Unexpected output shape: {:?}", shape);
        }

        // Directly convert the f32 view to an owned ArrayD<T> using `mapv`.
        // This avoids intermediate Vec allocations and is more efficient.
        let hidden_state_t = last_hidden_state_view.mapv(|val| T::from_f32(val).unwrap());

        // Reshape to 2D: (batch_size * sequence_length, hidden_size)
        let array = hidden_state_t
            .into_shape((shape[0] * shape[1], shape[2]))
            .context("reshape hidden state to 2D")?;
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
    pub fn new(model_path: &str, tokenizer_path: &str, optimization_level: i32, max_input_length: usize, inference_hardware: &str) -> Result<Self> {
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
    fn load_session(model_path: &str, optimization_level: i32, _inference_hardware: &str) -> Result<Session> {
        info!("Loading model from: {}", model_path);
        if !std::path::Path::new(model_path).exists() {
            info!("Model file not found: {}", model_path);
            bail!("Model file does not exist: {}", model_path);
        }

        // Create ONNX Runtime environment and build a session
        debug!("Creating ONNX Runtime environment.");
        // In ort 2.0, Environment is managed internally by SessionBuilder
        debug!("Environment created. Building session...");
        let mut builder = SessionBuilder::new().context("create ONNX Runtime session builder")?;
        let opt_level = match optimization_level {
            0 => GraphOptimizationLevel::Disable,
            1 => GraphOptimizationLevel::Level1,
            2 => GraphOptimizationLevel::Level2,
            3 => GraphOptimizationLevel::Level3,
            _ => {
                info!("Invalid optimization level: {}", optimization_level);
                bail!("Invalid optimization level: {}", optimization_level);
            }
        };
        debug!("Setting optimization level to: {:?}", opt_level);
        builder = builder
            .with_optimization_level(opt_level)
            .context("set ONNX optimization level")?;
    
        #[cfg(feature = "cuda")]
        if inference_hardware == "cuda" {
            builder = builder.with_execution_providers(vec![ort::execution_providers::CUDAExecutionProvider::default()])
                .context("enable CUDA execution provider")?;
        }

        let session = builder
            .commit_from_file(model_path)
            .context("load model into session")?;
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
    fn load_tokenizer(tokenizer_path: &str) -> Result<Tokenizer> {
        info!("Loading tokenizer from: {}", tokenizer_path);
        if !std::path::Path::new(tokenizer_path).exists() {
            info!("Tokenizer file not found: {}", tokenizer_path);
            bail!("Tokenizer file does not exist: {}", tokenizer_path);
        }
        let tokenizer = Tokenizer::from_file(tokenizer_path)
            .map_err(|e| anyhow!(e.to_string()))
            .context("load tokenizer from file")?;
        info!("Tokenizer loaded successfully.");
        Ok(tokenizer)
    }
}
