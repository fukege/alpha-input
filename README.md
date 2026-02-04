# alpha-input

## 模型下载与导出

1. 安装依赖：`pip install torch transformers optimum[onnxruntime] numpy lmdb tqdm`
2. 修改 `script/download.py` 第 18 行的模型 id（Hugging Face），建议默认或改为 `Qwen/Qwen3-0.6B`，在上一级目录找到模型文件夹
3. 分别在 `export_embeddings_lmdb.py` 和 `export_onnx.py` 底部查看参数，改为正确的模型路径（或直接在命令行中指定），运行后分别导出词嵌入数据库和模型相关文件

---

## C++ 调用 Rust 库（cxx 桥接）

本库以 **动态库** `libalpha_input.so`（`crate-type = ["cdylib"]`）形式构建，并通过 [**cxx**](https://github.com/dtolnay/cxx) 在 `src/cxx_bridge.rs` 中声明 C++ 可见的 FFI。C++ 侧包含生成的头文件 `cxx_bridge.rs.h`、cxx 运行时头 `cxx.h`，以及静态库 `libalpha-input-cxx.a`（桥接代码）与 `libcxxbridge1.a`（cxx 的 C++ 实现）。

### 对外 API（与 `cxx_bridge.rs` 一致）

- **`PredictiveSimilarity`**：由 `new_predictive_similarity(...)` 构造的 Rust 侧类型，在 C++ 中对应 `rust::Box<PredictiveSimilarity>`。
- **`new_predictive_similarity`**  
  参数依次为：`model_path`、`tokenizer_path`、`lmdb_path`（字符串路径）、`hidden_size`（如 `768`）、`optimization_level`（整数）、`max_input_length`、`inference_hardware`（如 `"cpu"`）。失败时通过 cxx 以 `rust::Error` 抛出。
- **`compute_similarities`**  
  输入当前前缀 `input` 与候选词列表 `candidates`，返回 `rust::Vec<Similarity>`；`Similarity` 含 `candidate`（字符串）与 `similarity`（`float`）。

### 构建顺序

1. **先编译 Rust 工程**（生成 `.so`、cxx 生成物与依赖）  
   在项目根目录执行：`cargo build` 或 `cargo build --release`。  
   `cpp_example/CMakeLists.txt` 里通过变量 `RUST_BUILD_PROFILE` 选择 `debug` / `release`，需与实际 `cargo` 构建一致。

2. **再配置并编译 C++ 示例**  
   进入 `cpp_example/`，使用 CMake 生成并编译（本仓库约定使用 **Ninja + Clang**）：

   ```bash
   cd cpp_example
   cmake -G Ninja -DCMAKE_CXX_COMPILER=clang++ ..
   ninja
   ```

   可执行文件名为 `alpha_input_cxx_example`（与 `CMakeLists.txt` 中 `add_executable` 一致）。

### 链接与头文件（CMake 已处理）

示例工程会自动查找：

| 产物 | 作用 |
|------|------|
| `target/<profile>/libalpha_input.so` | 主 Rust 动态库 |
| `target/<profile>/build/alpha-input-*/out/libalpha-input-cxx.a` | cxx 为 `cxx_bridge.rs` 生成的静态库 |
| `target/<profile>/build/cxx-*/out/libcxxbridge1.a` | cxx 的 C++ 侧实现 |
| `.../out/cxxbridge/include` 及 `alpha-input/src` | 含 `cxx_bridge.rs.h` 的包含路径 |
| `target/cxxbridge/rust/cxx.h` | cxx 公共头文件 |

链接顺序上需 **`libcxxbridge1.a` 在 `libalpha-input-cxx.a` 之前**（示例中已按此顺序）。

### C++ 代码要点（参见 `cpp_example/example.cpp`）

- 包含 `cxx.h` 与 `cxx_bridge.rs.h`，使用 `rust::cxxbridge1` 中的类型。
- 路径使用 `rust::Str` 传入 `new_predictive_similarity`。
- 候选词用 `rust::Vec<rust::String>` 构造，再转为 `rust::Slice<const rust::String>` 传给 `compute_similarities`。
- 捕获 `rust::Error`（`e.what()`）处理 Rust 侧错误。

### 运行时依赖与部署

- `libalpha_input.so` 依赖 **ONNX Runtime**（例如与构建时 ort 插件匹配的 `libonnxruntime.so`）。CMake 会尝试在 `target/.../build` 下定位该库，并设置链接时的 `-rpath-link`。
- 示例将可执行文件的 **RPATH 设为 `$ORIGIN`**，便于将可执行文件、`libalpha_input.so` 与 `libonnxruntime.so` 放在同一目录分发。若安装了 `patchelf`，还会在构建后对 `libalpha_input.so` 做 RPATH 修正；未安装时可能需在运行时通过 `LD_LIBRARY_PATH` 指定 ONNX Runtime 路径。

使用前请将 `example.cpp` 中的模型、分词器与 LMDB 路径改为本机实际路径。
