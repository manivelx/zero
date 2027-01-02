// Wakes ZERO when a Bluetooth headset's button is long-pressed. The headset
// sends "AT+BVRA=1", which the sound server does not act on, so it is read
// from the kernel's Bluetooth monitor. Needs CAP_NET_RAW and nothing else.
// Everything that passes is looked at for that one text and then forgotten:
// nothing is stored or printed.
//   zero-headset SOCKET_OF_ZERO
#include <cstdio>
#include <cstring>
#include <ctime>
#include <string>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

namespace {
struct HciAddress {
  unsigned short family, device, channel;
};
struct MonitorHeader {
  unsigned short opcode, index, length;
};
constexpr int kBluetooth = 31, kHci = 1, kMonitorChannel = 2;
constexpr unsigned short kEveryDevice = 0xffff;
// Data arriving from a device; what this computer sends is not matched.
constexpr unsigned short kReceived = 5;

void wake(const char *path) {
  sockaddr_un address{};
  address.sun_family = AF_UNIX;
  std::strncpy(address.sun_path, path, sizeof address.sun_path - 1);
  const int zero = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  if (zero < 0) return;
  if (connect(zero, reinterpret_cast<sockaddr *>(&address), sizeof address) == 0) {
    const char word[] = "wake\n";
    send(zero, word, sizeof word - 1, MSG_NOSIGNAL);
  }
  close(zero);
}
} // namespace

int main(int argc, char **argv) {
  if (argc != 2) {
    std::fputs("usage: zero-headset SOCKET_OF_ZERO\n", stderr);
    return 2;
  }
  const int monitor = socket(kBluetooth, SOCK_RAW | SOCK_CLOEXEC, kHci);
  const HciAddress address{kBluetooth, kEveryDevice, kMonitorChannel};
  if (monitor < 0 || bind(monitor, reinterpret_cast<const sockaddr *>(&address), sizeof address) != 0) {
    std::perror("zero-headset: cannot watch Bluetooth");
    return 1;
  }
  static char packet[65536 + sizeof(MonitorHeader)];
  timespec last{};
  for (;;) {
    const ssize_t got = recv(monitor, packet, sizeof packet, 0);
    if (got < 0) return 1;
    if (got < static_cast<ssize_t>(sizeof(MonitorHeader))) continue;
    MonitorHeader header;
    std::memcpy(&header, packet, sizeof header);
    if (header.opcode != kReceived) continue;
    if (!memmem(packet + sizeof header, got - sizeof header, "AT+BVRA=1", 9)) continue;
    timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    // One press can be sent more than once.
    if (now.tv_sec - last.tv_sec >= 3) {
      last = now;
      wake(argv[1]);
    }
  }
}
