// The log of a fish as a file, so that it survives the window.
//
// Nemesus on 21 November 2026 (translated from German), asked whether the log
// should also be written to a file: "Yes, build it". Until then it was only in
// the window and was gone at the next start.
//
// The files are in the folder `logs` next to the folder of the profiles, one
// per profile. They hold the same lines as the window: IDs and reasons, never
// the text of a message.

import 'dart:io';

import 'private_folder.dart';

/// An opened log file: where it is and how to append a line.
class OpenLog {
  const OpenLog(this.path, this.write);

  final String path;
  final void Function(String line) write;
}

/// Opens the log file of a profile. New lines go to the end; what earlier runs
/// wrote stays.
///
/// If the file is larger than [maxBytes], it first becomes `NAME.old.log`, and
/// an older one of that name disappears. That leaves at most two files per
/// profile, and none grows without end.
OpenLog openLogFile(String profilesDir, String profile, {int maxBytes = 1 << 20}) {
  final sep = Platform.pathSeparator;
  final dir = Directory('${Directory(profilesDir).parent.path}${sep}logs');
  createPrivate(dir);
  final file = File('${dir.path}$sep$profile.log');
  if (file.existsSync() && file.lengthSync() > maxBytes) {
    final old = File('${dir.path}$sep$profile.old.log');
    if (old.existsSync()) {
      old.deleteSync();
    }
    file.renameSync(old.path);
  }
  return OpenLog(
    file.path,
    // Every line to disk at once: after a crash, the last line in particular
    // should still be there.
    (line) => file.writeAsStringSync('$line\n', mode: FileMode.append, flush: true),
  );
}
