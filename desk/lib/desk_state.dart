// What the window knows: the list of profiles, whether the secrets are stored,
// and the one fish that this window started, together with the profiles it is
// serving right now.

import 'dart:async';

import 'package:flutter/foundation.dart';

import 'cli.dart';
import 'log_file.dart';
import 'model.dart';

class DeskState extends ChangeNotifier {
  DeskState(this.cli, {DateTime Function()? now, this.openLog})
    : _now = now ?? DateTime.now;

  /// Opens the log file of a profile in the folder next to the profiles. If not
  /// given (in tests), the log is only in the window.
  final OpenLog Function(String profilesDir, String profile)? openLog;

  /// The clock for the timestamps in the log. Fixed in tests.
  final DateTime Function() _now;

  final FishCli cli;

  ProfileList? list;
  KeyStatus? keys;

  /// The AI services the program names. As long as it cannot do that, the one
  /// service that existed before there was a selection stands here.
  List<Provider> providers = fallbackProviders;

  /// Whether [providers] really comes from the program. Only then does the
  /// window ask for the models of a particular service; an older program does
  /// not know this parameter.
  bool providersListed = false;

  /// Why the program could not name its services, in its wording. The window
  /// then stays usable, only without a selection.
  String? providersError;

  /// The languages the program suggests when one is entered. Empty as long as
  /// it has not named them; the language fields are then free fields as before.
  List<Language> languages = const [];
  bool _languagesListed = false;

  /// Why the overview could not be loaded, in the wording of the program.
  String? loadError;

  /// The service for an ID. An ID that the program does not name (any more)
  /// stays visible instead of silently becoming something else.
  Provider providerOf(String id) {
    for (final provider in providers) {
      if (provider.id == id) {
        return provider;
      }
    }
    return Provider(id: id, label: id, baseUrl: null, needsKey: true);
  }

  /// Whether the fish is on: whether this window started it and it is running.
  ///
  /// There is one switch for all profiles, none per profile. Nemesus on 21
  /// November 2026 (translated from German), after he had two profiles running
  /// on two servers and the bot looked green also where nothing was being
  /// translated: "We take down the switches for the individual profiles.
  /// Instead we build only one button. On and Off. Switches all profiles on or
  /// off. That also solves the problem right away when you have 20 profiles.
  /// And it can no longer be misunderstood."
  bool get on => _run != null;

  /// The profiles the fish is serving right now. It says so itself, in its
  /// output; the window believes only the fish.
  final Set<String> running = {};

  /// The profiles of which the fish has not yet said whether it serves them or
  /// why not.
  final Set<String> _starting = {};

  bool starting(String name) => _starting.contains(name);

  /// Why the fish could not be started or has ended by itself. That concerns
  /// all profiles, so it is not shown on a card.
  String? fishError;

  /// The last messages of the fish per profile, each with the time of day at
  /// which it arrived here. A line that names a profile (`[tea-time]`) is with
  /// that profile; one that concerns the whole fish, with all running ones.
  ///
  /// Nemesus on 21 November 2026 (translated from German): "The log files have
  /// no timestamp so far." The stamping is done here and not in the fish: the
  /// window knows the local time of the computer, the fish without a further
  /// library only UTC. Named limit: a fish that runs without the window stamps
  /// nothing.
  final Map<String, List<String>> _logs = {};

  /// Where the log of a profile is written in addition.
  final Map<String, OpenLog> _files = {};

  /// Why a single profile is not running while the fish is on.
  final Map<String, String> _runErrors = {};

  /// The last message in the wording of the fish, without timestamp.
  String? _lastLine;

  List<String> logOf(String name) => _logs[name] ?? const [];

  String? logPathOf(String name) => _files[name]?.path;

  String? runErrorOf(String name) => _runErrors[name];

  static const int logLimit = 200;

  FishRun? _run;
  bool _switching = false;
  StreamSubscription<String>? _lines;
  bool _disposed = false;
  bool _refreshing = false;

  Future<void> refresh() async {
    // The overview refreshes at an interval. If a call takes longer than the
    // interval, the calls should not pile up.
    if (_refreshing) {
      return;
    }
    _refreshing = true;
    // The services do not change while the window is open. So the question is
    // asked only until it has worked once. If it fails (an older program), the
    // rest of the window is not affected by it.
    if (!providersListed) {
      try {
        providers = await cli.providers();
        providersListed = true;
        providersError = null;
      } on CliException catch (e) {
        providersError = e.message;
      }
    }
    // The same for the language list. An older program does not know it; then
    // there are no suggestions, and nothing else is missing.
    if (!_languagesListed) {
      try {
        languages = await cli.languages();
        _languagesListed = true;
      } on CliException {
        // Deliberately silent: the fields take any word without a list too.
      }
    }
    try {
      final fresh = await cli.listProfiles();
      final freshKeys = await cli.keyStatus();
      list = fresh;
      keys = freshKeys;
      loadError = null;
      if (!freshKeys.matrix) {
        matrixDevice = null;
        _deviceAsked = false;
      } else if (!_deviceAsked) {
        _deviceAsked = true;
        unawaited(_askDevice());
      }
    } on CliException catch (e) {
      loadError = e.message;
    } finally {
      _refreshing = false;
      _changed();
    }
  }

  /// What the server shows about the device of the fish at Matrix
  /// ([deviceVerified] and the others); nothing as long as it has not been
  /// asked or has not answered.
  String? matrixDevice;
  bool _deviceAsked = false;

  /// Asks the server once per login, not at the interval of the overview: the
  /// question goes into the network, and the answer changes only when something
  /// changes at the account.
  Future<void> _askDevice() async {
    try {
      final status = await cli.matrixStatus(ask: true);
      matrixDevice = status.device;
    } on CliException {
      matrixDevice = null;
    }
    if (!_disposed) {
      _changed();
    }
  }

  /// After the window of the Matrix account: at the next refresh the server is
  /// asked again.
  void askDeviceAgain() => _deviceAsked = false;

  /// Switches the fish on: it serves all profiles that can be started. One that
  /// cannot be started says why on its card and does not hold up the others.
  Future<void> switchOn() async {
    if (_run != null || _switching) {
      return;
    }
    _switching = true;
    fishError = null;
    _runErrors.clear();
    _logs.clear();
    _files.clear();
    running.clear();
    _lastLine = null;
    // An answer is expected for every profile that the program considers valid.
    // Until it is there, the card shows "Starting".
    _starting
      ..clear()
      ..addAll([
        for (final entry in list?.profiles ?? const <ProfileEntry>[])
          if (entry.ok) entry.name,
      ]);
    _changed();
    final FishRun run;
    try {
      run = await cli.runAll();
    } on CliException catch (e) {
      fishError = e.message;
      _starting.clear();
      _changed();
      return;
    } finally {
      _switching = false;
    }
    _run = run;
    _lines = run.lines.listen(_addLine);
    _changed();

    unawaited(
      run.exitCode.then((code) async {
        if (!identical(_run, run)) {
          return;
        }
        final stoppedByUs = _stopping;
        _stopping = false;
        // Deliberately not awaited: nothing afterwards depends on it, and in
        // the tests of the window the waiting would never return (the answer
        // would run outside the clock set by the test).
        unawaited(_lines?.cancel());
        _lines = null;
        _run = null;
        running.clear();
        _starting.clear();
        _files.clear();
        if (!stoppedByUs) {
          // The fish has gone by itself. The reason is in its last lines; the
          // last one is highlighted.
          fishError = _lastLine ?? 'The fish ended with code $code and gave no reason.';
        }
        _changed();
        if (!_disposed) {
          await refresh();
        }
      }),
    );
  }

  bool _stopping = false;

  /// Switches the fish off, with all profiles.
  void switchOff() {
    final run = _run;
    if (run == null) {
      return;
    }
    _stopping = true;
    run.stop();
  }

  /// A profile was saved while the fish is on: the fish takes it up anew
  /// without disturbing the others. A new one is added, a changed one is
  /// reloaded.
  void saved(String name) {
    final run = _run;
    if (run == null) {
      return;
    }
    _runErrors.remove(name);
    _starting.add(name);
    run.say(running.contains(name) ? 'restart $name' : 'start $name');
    _changed();
  }

  /// On closing the window: end the fish at once, with all profiles.
  ///
  /// Named limit: the fish runs only as long as this window is open. If the
  /// window is ended hard (Task Manager, crash), the user interface gets no
  /// chance to do that, and the fish keeps running until someone ends it by
  /// hand.
  void stopNow() {
    _stopping = true;
    _run?.stop();
  }

  /// Stops the fish and waits until it has really ended, at most six seconds.
  /// Needed on closing the window: without the waiting the window would be gone
  /// before the fish could log out of Discord.
  Future<void> stopAndWait() async {
    final run = _run;
    if (run == null) {
      return;
    }
    _stopping = true;
    run.stop();
    await run.exitCode.timeout(const Duration(seconds: 6), onTimeout: () => -1);
  }

  void _addLine(String line) {
    _lastLine = line;
    final about = profileOfLine(line);
    if (about != null) {
      final (name, said) = about;
      if (said == 'serving') {
        running.add(name);
        _starting.remove(name);
        _runErrors.remove(name);
      } else if (said.startsWith(_cannotStart)) {
        // The fish could not take up this profile. The others keep running; the
        // reason is on this card.
        running.remove(name);
        _starting.remove(name);
        _runErrors[name] = said.substring(_cannotStart.length);
      } else if (said.startsWith(_cannotRestart)) {
        // The changed profile could not be loaded. The previous one keeps
        // running: better the old state than none.
        _starting.remove(name);
        _runErrors[name] =
            'Still running with the settings from before: ${said.substring(_cannotRestart.length)}';
      } else if (said.startsWith(_stopped)) {
        // A profile with tables at two doors runs at both or not at all. If one
        // door could not serve it, the fish stops it at the other too and says
        // here why.
        running.remove(name);
        _starting.remove(name);
        _runErrors[name] = said.substring(_stopped.length);
      } else if (said == 'no longer serving') {
        running.remove(name);
      }
    }
    // A line about a profile belongs to that profile. One about the whole fish
    // (connected, stopping) belongs to all that are running or just starting.
    final owners = about != null ? [about.$1] : {...running, ..._starting}.toList();
    final stamped = '${logStamp(_now())}  $line';
    for (final name in owners) {
      final log = _logOf(name);
      log.add(stamped);
      final file = _files[name];
      if (file != null) {
        try {
          file.write(stamped);
        } on Exception catch (e) {
          // Say it once, then do not fail again at every line.
          _files.remove(name);
          log.add('${logStamp(_now())}  desk: cannot write the log file: $e');
        }
      }
      if (log.length > logLimit) {
        log.removeRange(0, log.length - logLimit);
      }
    }
    _changed();
  }

  /// The log of a profile in this run. The first time, its file is opened too.
  /// A file that cannot be opened does not hold up the fish: the window says
  /// so, and the log is only there.
  List<String> _logOf(String name) {
    final known = _logs[name];
    if (known != null) {
      return known;
    }
    final log = _logs[name] = [];
    final open = openLog;
    final dir = list?.dir;
    if (open != null && dir != null) {
      try {
        _files[name] = open(dir, name);
      } on Exception catch (e) {
        log.add('${logStamp(_now())}  desk: cannot open the log file: $e');
      }
    }
    return log;
  }

  static const _cannotStart = 'cannot start: ';
  static const _cannotRestart = 'cannot restart: ';
  static const _stopped = 'stopped: ';

  void _changed() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    stopNow();
    _lines?.cancel();
    super.dispose();
  }
}

final _tagged = RegExp(r'^rusty-fish: \[([a-z0-9_-]+)\] (.*)$');

/// Which profile a line of the fish is about, and what it says:
/// `rusty-fish: [probe] consent stored` becomes (`probe`, `consent stored`). A
/// line about the whole fish names no profile.
(String, String)? profileOfLine(String line) {
  final match = _tagged.firstMatch(line);
  if (match == null) {
    return null;
  }
  return (match.group(1)!, match.group(2)!);
}

/// The timestamp of a log line: "2026-11-21 03:02:52", in the time that [at]
/// carries. With the date, because a fish can run across midnight.
String logStamp(DateTime at) {
  String two(int n) => n.toString().padLeft(2, '0');
  return '${at.year.toString().padLeft(4, '0')}-${two(at.month)}-${two(at.day)} '
      '${two(at.hour)}:${two(at.minute)}:${two(at.second)}';
}
