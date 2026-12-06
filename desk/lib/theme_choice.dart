// Light or dark.
//
// Noted by Nemesus on 21 November 2026: a switch between dark and light.
// Without a choice the window follows what is set in the system. Whoever switches
// finds their choice again at the next opening.
//
// The choice belongs to the window, not to the fish: it is in a small file of
// its own, `desk.json`, in the folder of rusty-fish, not in a profile.

import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';

import 'private_folder.dart';

/// The choice between light and dark that the whole window listens to.
class ThemeChoice extends ValueNotifier<ThemeMode> {
  ThemeChoice({ThemeMode initial = ThemeMode.system, this.remember}) : super(initial);

  /// Remembers the choice beyond the closing of the window. In tests not given:
  /// then it holds only for this run.
  final void Function(ThemeMode mode)? remember;

  /// Switches, starting from what is shown right now. That way the first click
  /// does something visible even when the window still follows the system.
  void toggle(Brightness shown) {
    value = shown == Brightness.dark ? ThemeMode.light : ThemeMode.dark;
    remember?.call(value);
  }
}

/// Where the window keeps its own setting: in the folder of rusty-fish, by the
/// same rule as the program (`home` in `rusty-fish/src/profiles.rs`):
/// `RUSTY_FISH_HOME`, otherwise under Windows `%APPDATA%\rusty-fish`, under
/// macOS `~/Library/Application Support/rusty-fish`, otherwise
/// `$XDG_CONFIG_HOME/rusty-fish` or `~/.config/rusty-fish`.
///
/// Until 25 November 2026 the window knew only Windows. Nemesus on that day
/// (translated from German), asked whether it should remember light and dark
/// under Linux too: "Yes, build it". Measured until then in the Linux Mint 22.3
/// of his virtual machine: the window builds and starts there unchanged, all
/// 176 tests pass, only this choice held merely as long as the window was open.
///
/// Named limits: if the place cannot be determined (neither `HOME` nor one of
/// the other values), the choice holds only as long as the window is open. The
/// rule for macOS is that of the program; the window was never built or
/// measured there.
String? deskSettingsPath({
  required Map<String, String> environment,
  required bool windows,
  bool macOS = false,
}) {
  final separator = windows ? r'\' : '/';
  // Set to empty counts as not set, as in the program.
  String set(String key) => environment[key]?.trim() ?? '';
  final home = set('RUSTY_FISH_HOME');
  if (home.isNotEmpty) {
    return '$home${separator}desk.json';
  }
  if (windows) {
    final appData = set('APPDATA');
    return appData.isEmpty ? null : '$appData${separator}rusty-fish${separator}desk.json';
  }
  final user = set('HOME');
  if (macOS) {
    return user.isEmpty ? null : '$user/Library/Application Support/rusty-fish/desk.json';
  }
  final config = set('XDG_CONFIG_HOME');
  if (config.isNotEmpty) {
    return '$config/rusty-fish/desk.json';
  }
  return user.isEmpty ? null : '$user/.config/rusty-fish/desk.json';
}

/// Reads the remembered choice. If the file is missing or cannot be read, the
/// window follows the system: no start fails because of a colour.
ThemeMode readThemeMode(String path) {
  try {
    final json = jsonDecode(File(path).readAsStringSync());
    return themeModeFromText(json is Map ? json['theme'] : null);
  } on Object {
    return ThemeMode.system;
  }
}

/// Remembers the choice. If that fails, it stays valid for this run.
void writeThemeMode(String path, ThemeMode mode) {
  try {
    final file = File(path);
    createPrivate(file.parent);
    file.writeAsStringSync('${jsonEncode({'theme': themeModeToText(mode)})}\n');
  } on Object {
    // The window keeps running; only the remembering is dropped.
  }
}

ThemeMode themeModeFromText(Object? text) => switch (text) {
  'light' => ThemeMode.light,
  'dark' => ThemeMode.dark,
  _ => ThemeMode.system,
};

String themeModeToText(ThemeMode mode) => switch (mode) {
  ThemeMode.light => 'light',
  ThemeMode.dark => 'dark',
  ThemeMode.system => 'system',
};
