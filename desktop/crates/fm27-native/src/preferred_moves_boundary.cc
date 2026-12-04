// Fixed compiler ABI/exception boundaries for verified normal game models.
// Private Rust adapters resolve exact entry/receiver/finite DataId/carrier first.
// Nothing here is registered in a request protocol.
#include <cstddef>
#include <cstdint>
#include <stdexcept>
#include <type_traits>

namespace {
struct BoolCarrier {
    std::uintptr_t handler;
    std::uint8_t value;
    std::uint8_t padding[7];
};
static_assert(sizeof(BoolCarrier) == 16 && alignof(BoolCarrier) == 8);
static_assert(offsetof(BoolCarrier, value) == 8);

template<class Return>
std::uint32_t model_set(std::uintptr_t entry, void* receiver,
                        std::uint32_t data_id, const void* carrier,
                        std::uint32_t* attempted, std::uint32_t* handled) noexcept {
    static_assert(std::is_same_v<Return, std::uint32_t>
               || std::is_same_v<Return, std::uint8_t>);
    if (!attempted || !handled) return 2;
    *attempted = 0;
    *handled = 0;
    if (!entry || !receiver || !data_id || !carrier) return 2;
    try {
        // The carrier is borrowed synchronously. Do not invent a wider return
        // ABI: Club returns uint8_t, while actual Player/FullContract use u32.
        using ModelSet = Return (*)(void*, std::uint32_t, const void*);
        *attempted = 1;
        *handled = static_cast<std::uint32_t>(
            reinterpret_cast<ModelSet>(entry)(receiver, data_id, carrier));
        return 0;
    } catch (...) {
        // A throw cannot prove absence of mutation or an emitted audit/job.
        return 1;
    }
}
}

extern "C" std::uint32_t fm27_model_set_u32_noexcept(
    std::uintptr_t entry, void* receiver, std::uint32_t data_id,
    const void* carrier, std::uint32_t* attempted,
    std::uint32_t* handled) noexcept {
    return model_set<std::uint32_t>(entry, receiver, data_id, carrier, attempted, handled);
}
extern "C" std::uint32_t fm27_model_set_u8_noexcept(
    std::uintptr_t entry, void* receiver, std::uint32_t data_id,
    const void* carrier, std::uint32_t* attempted,
    std::uint32_t* handled) noexcept {
    return model_set<std::uint8_t>(entry, receiver, data_id, carrier, attempted, handled);
}

// Own-code contract fixture only; it never loads/calls any game symbol.
namespace {
struct MockPlayer { std::uint64_t value; bool throw_after; };
std::uint32_t model_mock(void* object, std::uint32_t key, const void* raw) {
    auto* player = static_cast<MockPlayer*>(object);
    const auto* value = static_cast<const BoolCarrier*>(raw);
    if (key != 0x504d726c || value->handler != 0x1234 || value->value > 1) return 0;
    player->value = value->value;
    if (player->throw_after) throw std::runtime_error("own model fixture");
    return 0xa5000001; // The exact u32 result must survive unchanged.
}
std::uint8_t model_byte_mock(void* object, std::uint32_t key, const void* raw) {
    model_mock(object, key, raw);
    return 0xff; // The exact byte result must be zero-extended.
}
}
extern "C" std::uint32_t fm27_preferred_moves_boundary_contract_fixture() noexcept {
    BoolCarrier value{0x1234, 1, {0,0,0,0,0,0,0}};
    MockPlayer player{0, false};
    std::uint32_t attempted = 9, handled = 9;
    const auto entry = reinterpret_cast<std::uintptr_t>(&model_mock);
    const auto byte_entry = reinterpret_cast<std::uintptr_t>(&model_byte_mock);
    if (fm27_model_set_u32_noexcept(entry, &player, 0x504d726c, &value,
            &attempted, &handled) != 0 || attempted != 1
            || handled != 0xa5000001 || player.value != 1) return 1;
    if (fm27_model_set_u8_noexcept(byte_entry, &player, 0x504d726c, &value,
            &attempted, &handled) != 0 || attempted != 1 || handled != 0xff) return 2;
    player.throw_after = true;
    value.value = 0;
    if (fm27_model_set_u32_noexcept(entry, &player, 0x504d726c, &value,
            &attempted, &handled) != 1 || attempted != 1
            || handled != 0 || player.value != 0) return 3;
    player.value = 1;
    if (fm27_model_set_u8_noexcept(byte_entry, &player, 0x504d726c, &value,
            &attempted, &handled) != 1 || attempted != 1
            || handled != 0 || player.value != 0) return 4;
    if (fm27_model_set_u32_noexcept(0, &player, 0x504d726c, &value,
            &attempted, &handled) != 2 || attempted != 0 || handled != 0) return 5;
    if (fm27_model_set_u8_noexcept(0, &player, 0x504d726c, &value,
            &attempted, &handled) != 2 || attempted != 0 || handled != 0) return 6;
    return 0;
}
