// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Bindings to `plux_native`, built by `hook/build.dart` (ADR-0030). Only
/// `mmap/`, `zstd/`, the release store (`store/directory_sync.dart`,
/// `store/store_lock.dart`), the platform AEAD
/// (`security/platform_aead.dart`) and the platform services
/// (`platform/platform_services.dart`) call these; they check every bound
/// before a call.
///
/// The externals are private and called only from the wrappers in this
/// library: `.address` arguments need a trampoline that the compiler
/// generates with the call site, and an incremental compile (as
/// `flutter test` runs between test files) does not regenerate one in a
/// cached library for a call site in another.
library;

import 'dart:ffi';
import 'dart:typed_data';

/// A mapped file, as `plux_map` returns it.
final class NativeMapping extends Struct {
  /// The first mapped byte, or null for an empty file or an error.
  external Pointer<Uint8> address;

  /// The number of mapped bytes.
  @Uint64()
  external int length;

  /// The `errno` of a failure, else zero.
  @Int32()
  external int error;
}

@Native<Pointer<NativeMapping> Function(Pointer<Uint8>)>(
  symbol: 'plux_map',
  isLeaf: true,
)
external Pointer<NativeMapping> _map(Pointer<Uint8> path);

@Native<Void Function(Pointer<NativeMapping>)>(
  symbol: 'plux_release',
  isLeaf: true,
)
external void _release(Pointer<NativeMapping> mapping);

@Native<Int64 Function(Pointer<Uint8>, Uint64)>(
  symbol: 'plux_zstd_content_size',
  isLeaf: true,
)
external int _zstdContentSize(Pointer<Uint8> src, int length);

@Native<
  Int64 Function(
    Pointer<Uint8>,
    Uint64,
    Pointer<Uint8>,
    Uint64,
    Pointer<Uint8>,
    Uint64,
  )
>(symbol: 'plux_zstd_decompress', isLeaf: true)
external int _zstdDecompress(
  Pointer<Uint8> dst,
  int capacity,
  Pointer<Uint8> src,
  int length,
  Pointer<Uint8> dict,
  int dictLength,
);

@Native<Int32 Function(Pointer<Uint8>)>(symbol: 'plux_fsync_dir', isLeaf: true)
external int _fsyncDir(Pointer<Uint8> path);

/// `fsync` of the directory whose NUL-terminated UTF-8 name is [path];
/// returns 0 or the `errno` value.
int nativeFsyncDirectory(Uint8List path) => _fsyncDir(path.address);

@Native<Int64 Function(Int64, Int64)>(
  symbol: 'plux_store_lock_swap',
  isLeaf: true,
)
external int _storeLockSwap(int expected, int desired);

/// Sets the process-wide store lock to [desired] if it is [expected], as one
/// atomic step; returns what it was before. Zero is the free lock.
int nativeStoreLockSwap(int expected, int desired) =>
    _storeLockSwap(expected, desired);

@Native<Pointer<Uint8> Function()>(
  symbol: 'plux_storage_directory',
  isLeaf: true,
)
external Pointer<Uint8> _storageDirectory();

/// The storage directory the Android plugin gave the library, as UTF-8, or
/// null when none did.
Uint8List? nativeStorageDirectory() {
  final path = _storageDirectory();
  if (path == nullptr) return null;
  var length = 0;
  while (path[length] != 0) {
    length++;
  }
  return Uint8List.fromList(path.asTypedList(length));
}

/// Maps the file whose NUL-terminated UTF-8 name is [path] read-only;
/// null when out of memory.
Pointer<NativeMapping> nativeMap(Uint8List path) => _map(path.address);

/// Unmaps a mapping and frees its handle.
void nativeRelease(Pointer<NativeMapping> mapping) => _release(mapping);

/// The address of the release function, for a `NativeFinalizer`.
final Pointer<NativeFinalizerFunction> nativeReleaseAddress =
    Native.addressOf<NativeFunction<Void Function(Pointer<NativeMapping>)>>(
      _release,
    ).cast();

/// The content size a zstd frame declares; -1 when it declares none, -2
/// when it is not a zstd frame.
int nativeZstdContentSize(Uint8List src) =>
    _zstdContentSize(src.address, src.length);

/// Decodes one zstd frame [src] into [dst] with an optional raw-content
/// dictionary [dict] (empty for none); returns the bytes written or a
/// negative error.
int nativeZstdDecompress(Uint8List dst, Uint8List src, Uint8List dict) =>
    _zstdDecompress(
      dst.address,
      dst.length,
      src.address,
      src.length,
      dict.address,
      dict.length,
    );

@Native<
  Int64 Function(
    Int32,
    Pointer<Uint8>,
    Pointer<Uint8>,
    Pointer<Uint8>,
    Uint64,
    Pointer<Uint8>,
    Uint64,
    Pointer<Uint8>,
    Uint64,
  )
>(symbol: 'plux_aead', isLeaf: true)
external int _aead(
  int mode,
  Pointer<Uint8> key,
  Pointer<Uint8> nonce,
  Pointer<Uint8> aad,
  int aadLength,
  Pointer<Uint8> input,
  int inputLength,
  Pointer<Uint8> output,
  int outputCapacity,
);

/// The results of [nativeAead] that are not a length.
abstract final class NativeAeadResult {
  /// The platform has no native AES-GCM here.
  static const int unsupported = -1;

  /// The platform failed, or an argument has the wrong length.
  static const int failed = -2;

  /// The tag does not verify.
  static const int authentication = -3;

  /// The output buffer is too small.
  static const int capacity = -4;
}

/// Seals ([open] false) or opens ([open] true) one AES-256-GCM record with
/// the platform's implementation (ADR-0058): [key] is 32 bytes, [nonce] 12.
/// Sealing writes the ciphertext then the tag to [output], opening the
/// plaintext. Returns the bytes written or a [NativeAeadResult].
int nativeAead({
  required bool open,
  required Uint8List key,
  required Uint8List nonce,
  required Uint8List aad,
  required Uint8List input,
  required Uint8List output,
}) => _aead(
  open ? 1 : 0,
  key.address,
  nonce.address,
  aad.address,
  aad.length,
  input.address,
  input.length,
  output.address,
  output.length,
);
