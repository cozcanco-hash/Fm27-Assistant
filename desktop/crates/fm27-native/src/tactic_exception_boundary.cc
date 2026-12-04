// Private compiler-ABI/exception boundary for fixed, verified native helpers.
// No function/address/event identifier is accepted from the request protocol.
// All entry points contain foreign exceptions before returning into Rust.
#include <cstddef>
#include <cstdint>
#include <type_traits>
#include <cstring>

namespace {
struct Span {
    const std::uint8_t* pointer;
    std::size_t length;
};
struct RawValue {
    std::uintptr_t handler;
    std::uintptr_t payload;
};
// A nontrivial destructor selects the actual nontrivial C++ result ABI (x8
// indirect result on ARM64). This shim does not itself own the returned game
// value: successful construction explicitly transfers its two words to Rust,
// whose closed owner invokes the real verified native destructor once.
struct NontrivialValue {
    std::uintptr_t handler;
    std::uintptr_t payload;
    ~NontrivialValue() noexcept {}
};
struct NontrivialReader {
    void* pointer;
    ~NontrivialReader() noexcept {}
};
static_assert(sizeof(RawValue) == 16 && alignof(RawValue) == 8);
static_assert(sizeof(NontrivialValue) == 16);
static_assert(!std::is_trivially_destructible<NontrivialValue>::value);
static_assert(sizeof(NontrivialReader) == 8);
static_assert(!std::is_trivially_destructible<NontrivialReader>::value);
static_assert(sizeof(Span) == 16);
constexpr std::size_t kSnapshotCapacity = 32 * 1024;
struct FixedWriter {
    const std::uintptr_t* vtable;
    std::uint32_t references;
    std::uint32_t flags;
    std::uint32_t error;
    std::uint32_t padding;
    std::uint8_t* output;
    std::size_t capacity;
    std::size_t length;
    bool failed;
};
static_assert(offsetof(FixedWriter, error) == 0x10);
static_assert(offsetof(FixedWriter, output) == 0x18);
std::uint64_t unsupported_write_interface(FixedWriter* writer) noexcept {
    if (writer) { writer->error = 1; writer->failed = true; }
    return 0;
}
std::uint64_t bounded_write(FixedWriter* writer, const void* bytes,
                            std::size_t length) noexcept {
    if (!writer || writer->failed || writer->error) return 0;
    if (!length) return 1;
    if (!bytes || writer->length > writer->capacity
        || length > writer->capacity - writer->length) {
        writer->error = 1;
        writer->failed = true;
        return 0;
    }
    // Pointers originate in the pinned native encoder's preflighted source or
    // current call-stack spans, inside the same owned native frame. Never from
    // a request. The fixed capacity is checked BEFORE this nonallocating copy.
    std::memcpy(writer->output + writer->length, bytes, length);
    writer->length += length;
    return 1;
}
}

extern "C" std::uint32_t fm27_tactic_encode_snapshot(
    std::uintptr_t entry, const void* snapshot, std::uint8_t* output,
    std::size_t capacity, std::size_t* length, std::uint32_t* native_result) noexcept {
    if (!entry || !snapshot || !output || capacity != kSnapshotCapacity
        || !length || !native_result) return 2;
    *length = 0;
    *native_result = 0;
    const auto unused = reinterpret_cast<std::uintptr_t>(&unsupported_write_interface);
    const std::uintptr_t vtable[7] = {unused, unused, unused, unused, unused, unused,
                                     reinterpret_cast<std::uintptr_t>(&bounded_write)};
    FixedWriter writer{vtable, 1, 0, 0, 0, output, capacity, 0, false};
    void* stream = &writer;
    try {
        using Encode = std::uint32_t (*)(const void*, void**);
        *native_result = reinterpret_cast<Encode>(entry)(snapshot, &stream);
        if (stream != &writer || writer.failed || writer.error
            || writer.length > capacity || !writer.length || *native_result != 1) return 3;
        *length = writer.length;
        return 0;
    } catch (...) {
        return 1;
    }
}

// Fixed normal aggregate writer ABI. The last argument is always the genuine
// normal inclusion0; complete secondary values are observed independently.
// This writer does not allocate a native MemoryIO or mint a decode carrier.
static std::uint32_t encode_with_fixed_flag(
    std::uintptr_t entry, const void* model, std::uint8_t* output,
    std::size_t capacity, std::size_t* length, std::uint32_t* native_result,
    std::uint32_t fixed_flag) noexcept {
    if (length) *length = 0;
    if (native_result) *native_result = 0;
    if (!entry || !model || !output || capacity != kSnapshotCapacity
        || !length || !native_result) return 2;
    const auto unused = reinterpret_cast<std::uintptr_t>(&unsupported_write_interface);
    const std::uintptr_t vtable[7] = {unused, unused, unused, unused, unused, unused,
                                     reinterpret_cast<std::uintptr_t>(&bounded_write)};
    FixedWriter writer{vtable, 1, 0, 0, 0, output, capacity, 0, false};
    void* stream = &writer;
    try {
        using Encode = std::uint32_t (*)(const void*, void**, std::uint32_t);
        *native_result = reinterpret_cast<Encode>(entry)(model, &stream, fixed_flag);
        if (stream != &writer || writer.failed || writer.error
            || writer.length > capacity || !writer.length || *native_result != 1) return 3;
        *length = writer.length;
        return 0;
    } catch (...) {
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_encode_model(
    std::uintptr_t entry, const void* model, std::uint8_t* output,
    std::size_t capacity, std::size_t* length, std::uint32_t* native_result) noexcept {
    return encode_with_fixed_flag(entry, model, output, capacity, length, native_result, 0);
}
extern "C" std::uint32_t fm27_tactic_encode_slot(
    std::uintptr_t entry, const void* slot, std::uint8_t* output,
    std::size_t capacity, std::size_t* length, std::uint32_t* native_result) noexcept {
    return encode_with_fixed_flag(entry, slot, output, capacity, length, native_result, 1);
}

extern "C" std::uint32_t fm27_tactic_assign_model(
    std::uintptr_t entry, void* destination, const void* source,
    std::uint32_t* entered) noexcept {
    if (entered) *entered = 0;
    if (!entry || !destination || !source || !entered) return 2;
    try {
        using Assign = void* (*)(void*, const void*);
        *entered = 1;
        return reinterpret_cast<Assign>(entry)(destination, source) == destination ? 0 : 3;
    } catch (...) {
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_construct_snapshot(
    std::uintptr_t entry, void* storage, std::uint32_t* constructed) noexcept {
    if (!entry || !storage || !constructed) return 2;
    *constructed = 0;
    try {
        using Construct = void* (*)(void*, std::uint32_t);
        void* result = reinterpret_cast<Construct>(entry)(storage, 0);
        // A native constructor throw has already executed its own partial
        // member unwind. Only a returned constructor creates cleanup authority.
        *constructed = 1;
        return result == storage ? 0 : 2;
    } catch (...) {
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_copy_snapshot(
    std::uintptr_t entry, void* constructed_storage,
    const void* source) noexcept {
    if (!entry || !constructed_storage || !source) return 2;
    try {
        using Assign = void* (*)(void*, const void*);
        return reinterpret_cast<Assign>(entry)(constructed_storage, source)
                       == constructed_storage ? 0 : 2;
    } catch (...) {
        // Destination was already constructed. Its ordinary native members
        // retain cleanup responsibility; the caller must never call ctor again.
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_destroy_value(
    std::uintptr_t entry, void* value) noexcept {
    if (!entry || !value) return 2;
    try {
        using Destroy = void (*)(void*);
        reinterpret_cast<Destroy>(entry)(value);
        return 0;
    } catch (...) {
        // This is not proof of no release. Caller must never replay destruction.
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_set_tempo(
    std::uintptr_t entry, void* handler, const RawValue* payload,
    std::uint32_t* attempted) noexcept {
    if (!attempted) return 2;
    *attempted = 0;
    if (!entry || !handler || !payload || !payload->handler) return 2;
    try {
        // Exact normal consumer285b4..285c8 ABI. No caller supplies an event
        // identifier; this boundary can invoke only SetTacticTeamInstruction.
        using Event = void (*)(void*, std::uint32_t, const RawValue*);
        *attempted = 1;
        reinterpret_cast<Event>(entry)(handler, 0x48767636, payload);
        // Returning from the UI-model receiver is submission, not evidence of
        // persistence. Only a later independent stored read can confirm it.
        return 0;
    } catch (...) {
        return 1;
    }
}

// These facades describe only compiler ABI and exception/entry outcomes.
// Production must supply a separate private current-world/model/codec proof;
// no result here is gameplay authority or a successful commit receipt.
extern "C" std::uint32_t fm27_tactic_capture_model(
    std::uintptr_t entry, const void* model, RawValue* output,
    std::uint32_t* constructed) noexcept {
    if (output) *output = {0, 0};
    if (constructed) *constructed = 0;
    if (!entry || !model || !output || !constructed) return 2;
    try {
        // de84c: nontrivial16-byte result in x8, model in x0, flag0 in x1.
        using Capture = NontrivialValue (*)(const void*, std::uint32_t);
        auto value = reinterpret_cast<Capture>(entry)(model, 0);
        *output = {value.handler, value.payload};
        *constructed = 1;
        return 0;
    } catch (...) {
        // The callee owns partial-result unwind. No real game destructor is
        // run on this facade or on an unreturned Native TypedValue.
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_construct_model(
    std::uintptr_t entry, void* storage, std::uint32_t* constructed) noexcept {
    if (constructed) *constructed = 0;
    if (!entry || !storage || !constructed) return 2;
    try {
        using Construct = void* (*)(void*);
        auto result = reinterpret_cast<Construct>(entry)(storage);
        *constructed = 1;
        return result == storage ? 0 : 2;
    } catch (...) {
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_make_model_reader(
    std::uintptr_t entry, void* primary_handler, const RawValue* input,
    void** output, std::uint32_t* constructed) noexcept {
    if (output) *output = nullptr;
    if (constructed) *constructed = 0;
    if (!entry || !primary_handler || !input || !output || !constructed) return 2;
    try {
        //437d9c8 returns an8-byte NONTRIVIAL smart pointer in x8. A raw
        // Reader* result typedef would select the wrong native calling ABI.
        using MakeReader = NontrivialReader (*)(void*, const RawValue*);
        auto value = reinterpret_cast<MakeReader>(entry)(primary_handler, input);
        *output = value.pointer;
        *constructed = 1;
        return 0;
    } catch (...) {
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_read_model(
    std::uintptr_t entry, void* constructed_storage, void** owned_reader,
    std::uint32_t* native_success) noexcept {
    if (native_success) *native_success = 0;
    if (!entry || !constructed_storage || !owned_reader || !*owned_reader || !native_success) return 2;
    try {
        using Read = std::uint32_t (*)(void*, void**);
        //2e4e664 returns1 on success, unlike c8638's error0 convention.
        *native_success = reinterpret_cast<Read>(entry)(constructed_storage, owned_reader);
        return 0;
    } catch (...) {
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_apply_model(
    std::uintptr_t entry, void* private_model, void* human_root,
    std::uint32_t* entered) noexcept {
    if (entered) *entered = 0;
    if (!entry || !private_model || !human_root || !entered) return 2;
    try {
        // Genuine synchronous business operation2ecd4f0, fixed controls00.
        // x3 is the Human ROOT, never its PERSON secondary subobject.
        using Apply = void (*)(void*, std::uint32_t, std::uint32_t, void*);
        *entered = 1;
        reinterpret_cast<Apply>(entry)(private_model, 0, 0, human_root);
        return 0;
    } catch (...) {
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_parse_record(
    std::uintptr_t entry, const Span* bytes, RawValue* result) noexcept {
    if (!entry || !bytes || !bytes->pointer || !bytes->length || !result) return 2;
    result->handler = 0;
    result->payload = 0;
    try {
        using Parse = NontrivialValue (*)(const Span&);
        NontrivialValue value = reinterpret_cast<Parse>(entry)(*bytes);
        result->handler = value.handler;
        result->payload = value.payload;
        return 0;
    } catch (...) {
        // The native function owns its own construction/unwind on failure.
        // No destructible result has been transferred to Rust.
        return 1;
    }
}

extern "C" std::uint32_t fm27_tactic_record_map(
    std::uintptr_t entry, const RawValue* value, std::uintptr_t* result) noexcept {
    if (!entry || !value || !result) return 2;
    *result = 0;
    try {
        using Convert = std::uintptr_t (*)(const RawValue*);
        *result = reinterpret_cast<Convert>(entry)(value);
        return 0;
    } catch (...) { return 1; }
}

extern "C" std::uint32_t fm27_tactic_record_selector(
    std::uintptr_t entry, const RawValue* value, std::int32_t* result) noexcept {
    if (!entry || !value || !result) return 2;
    *result = 0;
    try {
        using Convert = std::int32_t (*)(const RawValue*);
        *result = reinterpret_cast<Convert>(entry)(value);
        return 0;
    } catch (...) { return 1; }
}

extern "C" std::uint32_t fm27_tactic_record_ordinal(
    std::uintptr_t entry, const RawValue* value, std::uint32_t* result) noexcept {
    if (!entry || !value || !result) return 2;
    *result = 0;
    try {
        using Convert = std::uint32_t (*)(const RawValue*);
        *result = reinterpret_cast<Convert>(entry)(value);
        return 0;
    } catch (...) { return 1; }
}

// Own-code fixtures have no game dependency and are referenced only by Rust's
// test target. They validate real C++ unwinding/nontrivial-result ABI and the
// sink's pre-copy bounds; no game pointer or entry is involved.
namespace {
struct FixtureException {};
void* fixture_construct(void* storage, std::uint32_t flag) {
    // Flag0 is part of clone admission:4802e30 must take its fixed-empty
    // branch, never traverse the unadmitted default-formation graph.
    return flag == 0 ? storage : nullptr;
}
void* fixture_construct_throw(void*, std::uint32_t) { throw FixtureException{}; }
void* fixture_copy_throw(void*, const void*) { throw FixtureException{}; }
void fixture_destroy_throw(void*) { throw FixtureException{}; }
NontrivialValue fixture_parse(const Span&) { return {0x1234, 0x5678}; }
NontrivialValue fixture_parse_throw(const Span&) { throw FixtureException{}; }
void fixture_event(void* target, std::uint32_t event, const RawValue* value) {
    auto* observed = static_cast<std::uint32_t*>(target);
    if (event == 0x48767636 && value->handler == 0x1234 && value->payload == 0x5678)
        ++*observed;
}
void fixture_event_throw(void*, std::uint32_t, const RawValue*) { throw FixtureException{}; }
std::uint32_t fixture_encode(const void*, void** stream) {
    auto* writer = static_cast<FixedWriter*>(*stream);
    using Write = std::uint64_t (*)(FixedWriter*, const void*, std::size_t);
    const auto write = reinterpret_cast<Write>(writer->vtable[6]);
    const std::uint8_t first[] = {1, 2, 3};
    const std::uint8_t second[] = {4, 5};
    return write(writer, first, sizeof(first)) && write(writer, second, sizeof(second));
}
std::uint32_t fixture_encode_overflow(const void*, void** stream) {
    auto* writer = static_cast<FixedWriter*>(*stream);
    using Write = std::uint64_t (*)(FixedWriter*, const void*, std::size_t);
    // Deliberately unreadable pointer is never dereferenced: the length must
    // be refused before memcpy. This tests the actual production sink.
    reinterpret_cast<Write>(writer->vtable[6])(
        writer, reinterpret_cast<const void*>(1), static_cast<std::size_t>(-1));
    return 1;
}
std::uint32_t fixture_encode_throw(const void*, void**) { throw FixtureException{}; }
std::uint32_t fixture_encode_replaced(const void*, void** stream) {
    *stream = nullptr;
    return 1;
}
}
extern "C" std::uint32_t fm27_tactic_boundary_contract_fixture() noexcept {
    std::uint32_t failures = 0;
    std::uint64_t storage[2] = {0, 0};
    std::uint32_t constructed = 7;
    if (fm27_tactic_construct_snapshot(reinterpret_cast<std::uintptr_t>(&fixture_construct),
                                       storage, &constructed) != 0 || constructed != 1) failures |= 1;
    constructed = 7;
    if (fm27_tactic_construct_snapshot(reinterpret_cast<std::uintptr_t>(&fixture_construct_throw),
                                       storage, &constructed) != 1 || constructed != 0) failures |= 2;
    if (fm27_tactic_copy_snapshot(reinterpret_cast<std::uintptr_t>(&fixture_copy_throw),
                                  storage, storage) != 1) failures |= 4;
    if (fm27_tactic_destroy_value(reinterpret_cast<std::uintptr_t>(&fixture_destroy_throw),
                                  storage) != 1) failures |= 8;
    const std::uint8_t byte = 9;
    const Span span{&byte, 1};
    RawValue value{0, 0};
    if (fm27_tactic_parse_record(reinterpret_cast<std::uintptr_t>(&fixture_parse), &span, &value)
            != 0 || value.handler != 0x1234 || value.payload != 0x5678) failures |= 16;
    if (fm27_tactic_parse_record(reinterpret_cast<std::uintptr_t>(&fixture_parse_throw), &span, &value)
            != 1 || value.handler != 0 || value.payload != 0) failures |= 32;
    value = {0x1234, 0x5678};
    std::uint32_t event_seen = 0;
    std::uint32_t attempted = 7;
    if (fm27_tactic_set_tempo(reinterpret_cast<std::uintptr_t>(&fixture_event), &event_seen,
                              &value, &attempted) != 0 || attempted != 1 || event_seen != 1)
        failures |= 1024;
    if (fm27_tactic_set_tempo(reinterpret_cast<std::uintptr_t>(&fixture_event_throw), &event_seen,
                              &value, &attempted) != 1 || attempted != 1)
        failures |= 2048;
    if (fm27_tactic_set_tempo(reinterpret_cast<std::uintptr_t>(&fixture_event), nullptr,
                              &value, &attempted) != 2 || attempted != 0 || event_seen != 1)
        failures |= 4096;
    std::uint8_t output[kSnapshotCapacity] = {};
    std::size_t length = 99;
    std::uint32_t native = 99;
    if (fm27_tactic_encode_snapshot(reinterpret_cast<std::uintptr_t>(&fixture_encode), storage,
                                    output, sizeof(output), &length, &native) != 0
        || length != 5 || native != 1 || output[0] != 1 || output[4] != 5 || output[5] != 0)
        failures |= 64;
    if (fm27_tactic_encode_snapshot(reinterpret_cast<std::uintptr_t>(&fixture_encode_overflow), storage,
                                    output, sizeof(output), &length, &native) != 3 || length != 0)
        failures |= 128;
    if (fm27_tactic_encode_snapshot(reinterpret_cast<std::uintptr_t>(&fixture_encode_throw), storage,
                                    output, sizeof(output), &length, &native) != 1 || length != 0)
        failures |= 256;
    if (fm27_tactic_encode_snapshot(reinterpret_cast<std::uintptr_t>(&fixture_encode_replaced), storage,
                                    output, sizeof(output), &length, &native) != 3 || length != 0)
        failures |= 512;
    return failures;
}
