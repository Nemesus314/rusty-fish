// Folders that the window creates itself, for its own account only.
//
// The fish creates its home and the folders in it with 0700 under Unix
// (`create_private` in `rusty-fish/src/profiles.rs`): profiles, state and logs
// hold names and IDs of people. The window creates two things itself, the
// folder `logs` and, for `desk.json`, the home if need be.
//
// Measured on 25 November 2026 in the Linux Mint 22.3 of Nemesus' virtual
// machine: `logs` came into being with 0775 and the log file with 0664, next to
// `profiles`, `secrets` and `matrix` with 0700. Nemesus on that day (translated
// from German), asked whether the window should do it like the fish: "Yes,
// align them".

import 'dart:io';

/// Creates a folder, together with everything above it that is still missing.
/// Under Linux and macOS for the own account only (0700), the way the fish
/// creates its folders.
///
/// Named limits:
/// - A folder that already exists stays as it is; as with the fish.
/// - Dart cannot set permissions itself. The folder is created with the
///   system's permissions and closed with `chmod` right after; for that moment
///   it is empty. If `chmod` is missing, it stays as it was created.
/// - Under Windows, whatever the user's folder prescribes anyway applies.
void createPrivate(Directory dir) {
  if (Platform.isWindows) {
    dir.createSync(recursive: true);
    return;
  }
  // Which folders are new can only be told before creating them.
  final fresh = <String>[];
  var at = dir.absolute;
  while (!at.existsSync()) {
    fresh.add(at.path);
    final above = at.parent;
    if (above.path == at.path) {
      break;
    }
    at = above;
  }
  dir.createSync(recursive: true);
  if (fresh.isEmpty) {
    return;
  }
  try {
    Process.runSync('chmod', ['700', ...fresh]);
  } on Object {
    // The window keeps running; the folder stays as the system created it.
  }
}
