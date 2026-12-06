// Rusty Fish, the window.
//
// Nemesus on 20 November 2026 (translated from German): "You open the Win
// program and get a window with all profiles. You can edit each one and save it
// afterwards. Saved profiles you can start. That way users also have the
// overview right away of which chat the stuff goes into and who it is meant
// for."
//
// The window is only the front. A profile remains a file of the program
// `rusty-fish`, and the same profile runs on a server without a screen, without
// this window.

import 'dart:io';

import 'package:material_ui/material_ui.dart';

import 'cli.dart';
import 'envelope.dart';
import 'log_file.dart';
import 'overview.dart';
import 'start.dart';
import 'theme_choice.dart';

export 'start.dart';
export 'theme_choice.dart';

void main(List<String> args) {
  WidgetsFlutterBinding.ensureInitialized();
  final location = locateFish(
    environment: Platform.environment,
    ownExecutable: Platform.resolvedExecutable,
    exists: (path) => File(path).existsSync(),
    windows: Platform.isWindows,
  );
  final exe = location.found;
  // Light or dark: what was chosen last time, otherwise as the system has it.
  final settings = deskSettingsPath(
    environment: Platform.environment,
    windows: Platform.isWindows,
    macOS: Platform.isMacOS,
  );
  runApp(
    DeskApp(
      cli: exe == null ? null : ProcessFishCli(exe),
      location: location,
      openLog: openLogFile,
      startWith: StartRequest.fromArgs(args),
      // Only under Windows does the fish ask the system to stay awake
      // (`rusty-fish/src/awake.rs`).
      keepsAwake: Platform.isWindows,
      theme: ThemeChoice(
        initial: settings == null ? ThemeMode.system : readThemeMode(settings),
        remember: settings == null ? null : (mode) => writeThemeMode(settings, mode),
      ),
    ),
  );
}

class DeskApp extends StatefulWidget {
  const DeskApp({
    super.key,
    required this.cli,
    this.location,
    this.refreshEvery = const Duration(seconds: 4),
    this.today,
    this.now,
    this.openLog,
    this.startWith,
    this.theme,
    this.keepsAwake = true,
    this.files = const SystemFileChooser(),
  });

  /// Asks for the place of a file, for "Export…" and "Import…". In tests a
  /// fake, so that no dialog of the system opens.
  final FileChooser files;

  /// The choice between light and dark. If not given, the window follows the
  /// system and remembers a switch only for this run.
  final ThemeChoice? theme;

  /// Whether the fish keeps the computer awake on this system while it is on.
  /// What the hint in the overview says depends on this.
  final bool keepsAwake;

  /// The clock for the timestamps in the log. Fixed in tests.
  final DateTime Function()? now;

  /// Opens the log file of a profile. None in tests.
  final OpenLog Function(String profilesDir, String profile)? openLog;

  /// What the window should open with. If not given, with the overview.
  final StartRequest? startWith;

  /// The access to the program. If it is missing, the program was not found.
  final FishCli? cli;

  /// Where the program was looked for.
  final FishLocation? location;

  /// The interval at which the overview refreshes. Off in tests.
  final Duration? refreshEvery;

  /// Today's date, as the fish counts it. Fixed in tests.
  final String Function()? today;

  @override
  State<DeskApp> createState() => _DeskAppState();
}

class _DeskAppState extends State<DeskApp> {
  late final ThemeChoice _theme = widget.theme ?? ThemeChoice();

  /// The same seed colour for both variants, so that light and dark can be
  /// recognised as the same window.
  static const _seed = Color(0xFF1F6F8B);

  @override
  Widget build(BuildContext context) {
    final cli = widget.cli;
    return ValueListenableBuilder<ThemeMode>(
      valueListenable: _theme,
      builder: (context, mode, _) => MaterialApp(
        title: 'Rusty Fish',
        debugShowCheckedModeBanner: false,
        themeMode: mode,
        theme: ThemeData(colorScheme: ColorScheme.fromSeed(seedColor: _seed)),
        darkTheme: ThemeData(
          colorScheme: ColorScheme.fromSeed(seedColor: _seed, brightness: Brightness.dark),
        ),
        home: cli == null
            ? MissingFishPage(checked: widget.location?.checked ?? const [])
            : OverviewPage(
                cli: cli,
                refreshEvery: widget.refreshEvery,
                today: widget.today ?? utcToday,
                now: widget.now,
                openLog: widget.openLog,
                startWith: widget.startWith,
                theme: _theme,
                keepsAwake: widget.keepsAwake,
                files: widget.files,
              ),
      ),
    );
  }
}

/// The fish counts its days in UTC. The window must count the same way,
/// otherwise at midnight it shows yesterday's usage as today's.
String utcToday() {
  final now = DateTime.now().toUtc();
  String two(int n) => n.toString().padLeft(2, '0');
  return '${now.year}-${two(now.month)}-${two(now.day)}';
}

/// The program `rusty-fish` is missing. The window then does not crash but says
/// where it looked.
class MissingFishPage extends StatelessWidget {
  const MissingFishPage({super.key, required this.checked});

  final List<String> checked;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: const Text('Rusty Fish')),
      body: Padding(
        padding: const EdgeInsets.all(24),
        child: SelectionArea(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                'The program rusty-fish was not found.',
                style: theme.textTheme.titleLarge,
              ),
              const SizedBox(height: 12),
              const Text(
                'This window only shows and edits profiles. The work is done '
                'by the program, so it has to be reachable. These places were '
                'checked, in this order:',
              ),
              const SizedBox(height: 12),
              for (final path in checked)
                Padding(
                  padding: const EdgeInsets.only(bottom: 4),
                  child: Text(
                    path,
                    style: const TextStyle(fontFamily: 'Consolas'),
                  ),
                ),
              const SizedBox(height: 12),
              const Text(
                'Put the program next to this one, or set the environment '
                'variable RUSTY_FISH_EXE to its full path, then start this '
                'window again.',
              ),
            ],
          ),
        ),
      ),
    );
  }
}
