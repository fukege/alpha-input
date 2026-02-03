#include <iostream>
#include <vector>
#include <string>
#include <utility> // Required for std::move and potentially other utilities for range-based for loops
#include <exception> // Explicitly include for std::exception
#include "cxx.h" // Include cxx.h for rust::Error and other core cxxbridge types

// Include the CXX-generated header
#include "cxx_bridge.rs.h"

// Bring cxxbridge types and functions into scope
using namespace rust::cxxbridge1;

int main() {
    std::cout << "Starting C++ example calling Rust functions..." << std::endl;

    // Dummy paths for demonstration. Replace with actual paths to your model, tokenizer, and LMDB.
    const std::string model_path_str = "/home/kar/code/alpha-input/model/model.onnx";
    const std::string tokenizer_path_str = "/home/kar/code/alpha-input/model/tokenizer.json";
    const std::string lmdb_path_str = "/home/kar/code/alpha-input/model/embeddings_lmdb_v2"; // This should be a directory

    // Convert std::string to rust::Str
    rust::Str model_path = model_path_str;
    rust::Str tokenizer_path = tokenizer_path_str;
    rust::Str lmdb_path = lmdb_path_str;

    try {
        // Create an instance of PredictiveSimilarity from Rust
        rust::Box<PredictiveSimilarity> predictive_similarity = new_predictive_similarity(
            model_path,
            tokenizer_path,
            lmdb_path,
            768,
            0, // optimization_level
            128, // max_input_length
            "cpu" // inference_hardware
        );

        std::cout << "PredictiveSimilarity instance created." << std::endl;

        for(;;){
            std::getchar();
        // Define input and candidates
        std::string input_str = "明天就要考试了,现在要";
        std::vector<std::string> candidate_strs = {"复习", "风险", "方向"};

        // Convert std::string input to rust::Str
        rust::Str input = input_str;

        // Convert std::vector<std::string> candidates to rust::Vec<rust::String>
        rust::Vec<rust::String> candidates;
        for (const auto& s : candidate_strs) {
            candidates.push_back(rust::String(s));
        }

        // Compute similarities
        // Create a rust::Slice from the rust::Vec's data and size
        rust::Slice<const rust::String> candidates_slice(candidates.data(), candidates.size());
        rust::Vec<Similarity> similarities = predictive_similarity->compute_similarities(input, candidates_slice);

        std::cout << "Similarities computed:" << std::endl;
        for (const auto& sim : similarities) {
            // Access candidate as a std::string for printing
            std::cout << "  Candidate: '" << static_cast<std::string>(sim.candidate) << "', Similarity: " << sim.similarity << std::endl;
        }
        }
        
    } catch (const rust::Error& e) {
        std::cerr << "Rust error: " << e.what() << std::endl;
        return 1;
    } catch (const std::exception& e) {
        std::cerr << "C++ error: " << e.what() << std::endl;
        return 1;
    }

    std::cout << "C++ example finished successfully." << std::endl;

    return 0;
}
