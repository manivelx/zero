// The "Hey Zero" detector. Reads 16 kHz mono f32 sound on stdin and prints a
// line each time the phrase is heard. Runs on the CPU; keeps nothing.
//
// The library forgets its state every 1.5 s of silence, and a phrase that
// starts just then is lost. So besides the stream that hears everything, a
// second one starts afresh whenever sound follows quiet.
//   zero-wake MODEL_DIR THRESHOLD
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <unistd.h>

#include "sherpa-onnx/c-api/c-api.h"

namespace {
constexpr int kChunk = 1600;      // 0.1 s
constexpr int kPreroll = 5;       // chunks replayed to a fresh stream
constexpr int kQuietChunks = 10;  // this much quiet, then sound, starts one
constexpr int kDebounce = 20;     // both streams may hear the same phrase
using Chunk = std::array<float, kChunk>;

// True if this stream has just heard the phrase.
bool hear(const SherpaOnnxKeywordSpotter *spotter, const SherpaOnnxOnlineStream *stream,
          const Chunk &chunk) {
  bool heard = false;
  SherpaOnnxOnlineStreamAcceptWaveform(stream, 16000, chunk.data(), kChunk);
  while (SherpaOnnxIsKeywordStreamReady(spotter, stream)) {
    SherpaOnnxDecodeKeywordStream(spotter, stream);
    const SherpaOnnxKeywordResult *result = SherpaOnnxGetKeywordResult(spotter, stream);
    if (result && result->keyword && result->keyword[0]) {
      heard = true;
      SherpaOnnxResetKeywordStream(spotter, stream);
    }
    SherpaOnnxDestroyKeywordResult(result);
  }
  return heard;
}
} // namespace

int main(int argc, char **argv) {
  if (argc != 3) {
    std::fputs("usage: zero-wake MODEL_DIR THRESHOLD\n", stderr);
    return 2;
  }
  const std::string dir = std::string(argv[1]) + "/";
  const std::string encoder = dir + "encoder.onnx", decoder = dir + "decoder.onnx",
                    joiner = dir + "joiner.onnx", tokens = dir + "tokens.txt",
                    keywords = dir + "keywords.txt";

  SherpaOnnxKeywordSpotterConfig config;
  std::memset(&config, 0, sizeof config);
  config.feat_config.sample_rate = 16000;
  config.feat_config.feature_dim = 80;
  config.model_config.transducer.encoder = encoder.c_str();
  config.model_config.transducer.decoder = decoder.c_str();
  config.model_config.transducer.joiner = joiner.c_str();
  config.model_config.tokens = tokens.c_str();
  config.model_config.num_threads = 1;
  config.model_config.provider = "cpu";
  config.max_active_paths = 4;
  config.num_trailing_blanks = 1;
  config.keywords_score = 1.5f;
  config.keywords_threshold = std::strtof(argv[2], nullptr);
  config.keywords_file = keywords.c_str();

  const SherpaOnnxKeywordSpotter *spotter = SherpaOnnxCreateKeywordSpotter(&config);
  if (!spotter) return 1;
  const SherpaOnnxOnlineStream *steady = SherpaOnnxCreateKeywordStream(spotter);
  const SherpaOnnxOnlineStream *fresh = SherpaOnnxCreateKeywordStream(spotter);

  std::array<Chunk, kPreroll> recent{};
  Chunk chunk;
  size_t held = 0;
  long count = 0, last = -kDebounce;
  int quiet = kQuietChunks;
  float floor = 0.01f;
  for (;;) {
    const ssize_t got = read(0, reinterpret_cast<char *>(chunk.data()) + held, sizeof chunk - held);
    if (got <= 0) break;
    held += static_cast<size_t>(got);
    if (held < sizeof chunk) continue;
    held = 0;

    float sum = 0;
    for (const float sample : chunk) sum += sample * sample;
    const float level = std::sqrt(sum / kChunk);
    // The room's own noise: quick to fall, slow to rise.
    floor = level < floor ? level : std::min(floor * 1.01f + 0.00001f, level);
    const bool loud = level > std::clamp(floor * 3.0f, 0.006f, 0.05f);

    bool heard = hear(spotter, steady, chunk);
    if (loud && quiet >= kQuietChunks) {
      SherpaOnnxResetKeywordStream(spotter, fresh);
      for (int i = 0; i < kPreroll; ++i) {
        heard |= hear(spotter, fresh, recent[(count + i) % kPreroll]);
      }
    }
    quiet = loud ? 0 : quiet + 1;
    // Fed only while there is something to hear.
    if (quiet < 2 * kQuietChunks) heard |= hear(spotter, fresh, chunk);
    recent[count % kPreroll] = chunk;

    if (heard && count - last >= kDebounce) {
      last = count;
      std::puts("wake");
      std::fflush(stdout);
    }
    ++count;
  }
  SherpaOnnxDestroyOnlineStream(steady);
  SherpaOnnxDestroyOnlineStream(fresh);
  SherpaOnnxDestroyKeywordSpotter(spotter);
  return 0;
}
