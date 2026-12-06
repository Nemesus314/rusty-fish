// The only place where the user interface talks to the program `rusty-fish`.
// The user interface reads and writes no profile file itself; it calls the
// program and exchanges JSON. The same profiles later run on a server without a
// screen, so the program remains the single source of truth about what a valid
// profile is.

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'model.dart';

/// What the program gives as the reason when it refuses something. The text is
/// shown to the person word for word.
class CliException implements Exception {
  CliException(this.message);

  final String message;

  @override
  String toString() => message;
}

/// A running fish.
abstract class FishRun {
  /// Its messages, line by line. Only IDs and reasons, never the text of a
  /// message: that is how the fish writes them.
  Stream<String> get lines;

  /// Ends when the fish ends, even without anyone stopping it.
  Future<int> get exitCode;

  /// Says a line to the running fish: `start NAME` adds another profile,
  /// `stop NAME` takes one away. The others keep running.
  void say(String line);

  /// Stops the whole fish.
  void stop();
}

abstract class FishCli {
  Future<ProfileList> listProfiles();

  Future<ProfileDoc> showProfile(String name);

  Future<void> saveProfile(ProfileDoc doc);

  /// Moves the profile to the trash of the program.
  Future<void> deleteProfile(String name);

  /// What is in the trash. An older program does not know the call and refuses
  /// it.
  Future<Trash> trash();

  /// Puts an entry of the trash back, under its old name or under [name].
  /// Returns the name under which the profile now stands.
  Future<String> restoreProfile(String id, {String? name});

  /// Erases an entry of the trash for good.
  Future<void> eraseProfile(String id);

  Future<KeyStatus> keyStatus();

  /// The AI services the program knows. The window shows exactly this list. An
  /// older program does not know the call and refuses it.
  Future<List<Provider>> providers();

  /// The languages the program suggests when one is entered. An older program
  /// does not know the call and refuses it.
  Future<List<Language>> languages();

  /// [entry] is the name of the entry in the credential store: [botTokenEntry]
  /// or the ID of a service.
  Future<void> setKey(String entry, String value);

  Future<void> forgetKey(String entry);

  /// The models the stored key sees at this service.
  ///
  /// Without [provider] the window asks the way it did before there was a
  /// selection. It needs that only towards an older program that names no
  /// services.
  Future<List<String>> models({String? provider, String? baseUrl});

  /// The link with which one's own bot gets onto a Discord server. It contains
  /// the ID of the bot and no secret. An older program does not know the call
  /// and refuses it.
  Future<String> inviteLink();

  /// Whether and as whom the fish is logged in at Matrix. An older program does
  /// not know the call and refuses it.
  ///
  /// With [ask] the program also asks the server whether the device of the fish
  /// is countersigned by the account and whether the access is still valid.
  /// That needs the network and can take some seconds.
  Future<MatrixStatus> matrixStatus({bool ask = false});

  /// Logs the fish in at its Matrix account. The password goes in over standard
  /// input and is not kept by the program. What comes back is what the program
  /// says about it.
  ///
  /// [recovery] is the recovery key of the account, if it has one: with it the
  /// device of the fish identifies itself. It goes the same way as the password
  /// and is kept just as little.
  Future<String> matrixLogin(String user, String password, {String recovery = ''});

  /// Logs the fish out of Matrix and empties its device keys.
  Future<String> matrixLogout();

  /// Writes the envelope to [path]: all profiles, the bot token and the AI
  /// keys, sealed with the password. Both typed passwords go in over standard
  /// input; whether they are the same and long enough is decided by the
  /// program. It never replaces an existing file. An older program does not
  /// know the call and refuses it.
  Future<EnvelopeWritten> writeEnvelope(String path, String password, String again);

  /// Opens the envelope in [path] with the password and takes in what is in it.
  /// What is already here is not replaced but refused and named. With a wrong
  /// password nothing changes.
  Future<EnvelopeRead> readEnvelope(String path, String password);

  /// Starts the fish with all saved profiles. One that cannot be started says
  /// why in the output and stays away.
  Future<FishRun> runAll();

  /// The description of the program that one gives an AI to explain it. It
  /// comes from the program itself, so that it belongs to that program's
  /// version. An older program does not know the call and refuses it.
  Future<String> guide();
}

/// The real implementation: calls the program.
///
/// Secrets and profiles go in over standard input, never as an argument.
/// Arguments are in the process list of the system and would be readable there
/// for other programs.
class ProcessFishCli implements FishCli {
  ProcessFishCli(this.exe);

  final String exe;

  @override
  Future<ProfileList> listProfiles() async {
    final out = await _call(['profile', 'list', '--json']);
    return ProfileList.fromJson(_object(out));
  }

  @override
  Future<ProfileDoc> showProfile(String name) async {
    final out = await _call(['profile', 'show', name, '--json']);
    return ProfileDoc.fromJson(_object(out));
  }

  @override
  Future<void> saveProfile(ProfileDoc doc) async {
    await _call(['profile', 'save', doc.name], input: jsonEncode(doc.toJson()));
  }

  @override
  Future<void> deleteProfile(String name) async {
    await _call(['profile', 'delete', name]);
  }

  @override
  Future<Trash> trash() async {
    final out = await _call(['profile', 'trash', '--json']);
    return Trash.fromJson(_object(out));
  }

  @override
  Future<String> restoreProfile(String id, {String? name}) async {
    final out = await _call(['profile', 'restore', id, if (name != null) ...['--name', name]]);
    // `Profile "tea" is back.` The name is between the quotation marks.
    final said = RegExp('"([^"]+)"').firstMatch(out)?.group(1);
    return said ?? name ?? id;
  }

  @override
  Future<void> eraseProfile(String id) async {
    await _call(['profile', 'erase', id]);
  }

  @override
  Future<KeyStatus> keyStatus() async {
    final out = await _call(['key', 'status', '--json']);
    return KeyStatus.fromJson(_object(out));
  }

  @override
  Future<List<Provider>> providers() async {
    final out = await _call(['providers', '--json']);
    final decoded = _decode(out);
    if (decoded is! List) {
      throw CliException('rusty-fish answered in an unexpected form.');
    }
    final list = [
      for (final item in decoded)
        if (item is Map)
          Provider.fromJson(item.map((key, value) => MapEntry('$key', value))),
    ];
    if (list.isEmpty) {
      throw CliException('rusty-fish named no AI service.');
    }
    return list;
  }

  @override
  Future<List<Language>> languages() async {
    final list = _object(await _call(['languages', '--json']))['languages'];
    if (list is! List) {
      throw CliException('rusty-fish answered in an unexpected form.');
    }
    return [
      for (final item in list)
        if (item is Map)
          Language.fromJson(item.map((key, value) => MapEntry('$key', value))),
    ].where((language) => language.name.isNotEmpty).toList();
  }

  @override
  Future<void> setKey(String entry, String value) async {
    await _call(['key', 'set', entry, '--stdin'], input: '$value\n');
  }

  @override
  Future<void> forgetKey(String entry) async {
    await _call(['key', 'forget', entry]);
  }

  @override
  Future<List<String>> models({String? provider, String? baseUrl}) async {
    final url = baseUrl?.trim() ?? '';
    final out = await _call([
      'models',
      if (provider != null) ...['--provider', provider],
      if (url.isNotEmpty) ...['--base-url', url],
      '--json',
    ]);
    final decoded = _decode(out);
    if (decoded is! List) {
      throw CliException('rusty-fish answered in an unexpected form.');
    }
    return [for (final item in decoded) '$item'];
  }

  @override
  Future<FishRun> runAll() async {
    final Process process;
    try {
      process = await Process.start(exe, ['run', '--all']);
    } on ProcessException catch (e) {
      throw CliException('Cannot start rusty-fish: ${e.message}');
    }
    return _ProcessRun(process);
  }

  @override
  Future<MatrixStatus> matrixStatus({bool ask = false}) async {
    if (ask) {
      try {
        final out = await _call(['matrix', 'status', '--json', '--ask']);
        return MatrixStatus.fromJson(_object(out));
      } on CliException {
        // A program from before 23 November 2026 does not know the question to
        // the server. Then what it says without it remains.
      }
    }
    final out = await _call(['matrix', 'status', '--json']);
    return MatrixStatus.fromJson(_object(out));
  }

  // The ID of the account is no secret and may be an argument. The password may
  // not: it goes over standard input.
  @override
  Future<String> matrixLogin(String user, String password, {String recovery = ''}) => _call([
    'matrix',
    'login',
    '--user',
    user,
    '--stdin',
  ], input: '$password\n$recovery\n');

  @override
  Future<String> matrixLogout() => _call(['matrix', 'logout']);

  // The place of the file is no secret and may be an argument. The password may
  // not: it goes over standard input, twice when writing.
  @override
  Future<EnvelopeWritten> writeEnvelope(String path, String password, String again) async {
    final out = await _call([
      'envelope',
      'write',
      path,
      '--stdin',
      '--json',
    ], input: '$password\n$again\n');
    return EnvelopeWritten.fromJson(_object(out));
  }

  @override
  Future<EnvelopeRead> readEnvelope(String path, String password) async {
    final out = await _call(['envelope', 'read', path, '--stdin', '--json'], input: '$password\n');
    return EnvelopeRead.fromJson(_object(out));
  }

  @override
  Future<String> guide() => _call(['guide']);

  @override
  Future<String> inviteLink() async => (await _call(['invite'])).trim();

  Future<String> _call(List<String> args, {String? input}) async {
    final Process process;
    try {
      process = await Process.start(exe, args);
    } on ProcessException catch (e) {
      throw CliException('Cannot start rusty-fish: ${e.message}');
    }
    // Listen first, then write: otherwise a program that outputs a lot can wait
    // for us while we wait for it.
    final stdoutText = process.stdout.transform(utf8.decoder).join();
    final stderrText = process.stderr.transform(utf8.decoder).join();
    if (input != null) {
      process.stdin.add(utf8.encode(input));
    }
    try {
      await process.stdin.close();
    } on IOException {
      // The program has already closed its input. What it says about that is in
      // its error text.
    }
    final code = await process.exitCode;
    final out = await stdoutText;
    final err = await stderrText;
    if (code != 0) {
      throw CliException(_reason(err, out, code));
    }
    return out;
  }

  Map<String, dynamic> _object(String text) {
    final decoded = _decode(text);
    if (decoded is! Map) {
      throw CliException('rusty-fish answered in an unexpected form.');
    }
    return decoded.map((key, value) => MapEntry('$key', value));
  }

  Object? _decode(String text) {
    try {
      return jsonDecode(text);
    } on FormatException {
      throw CliException('rusty-fish answered with something that is not JSON.');
    }
  }
}

/// The reason, as the program gives it, without its prefix.
String _reason(String err, String out, int code) {
  var text = err.trim();
  if (text.isEmpty) {
    text = out.trim();
  }
  if (text.isEmpty) {
    return 'rusty-fish ended with code $code and gave no reason.';
  }
  const prefix = 'rusty-fish: ';
  return text.startsWith(prefix) ? text.substring(prefix.length) : text;
}

class _ProcessRun implements FishRun {
  _ProcessRun(this._process) {
    // The fish writes its messages to standard error. Standard output is read
    // along, so that nothing is lost and the fish never hangs on a full pipe.
    _listen(_process.stderr);
    _listen(_process.stdout);
    _process.exitCode.then((_) async {
      await Future.wait(_done);
      await _lines.close();
    });
  }

  final Process _process;
  final _lines = StreamController<String>.broadcast();
  final _done = <Future<void>>[];

  void _listen(Stream<List<int>> source) {
    final finished = Completer<void>();
    _done.add(finished.future);
    source
        .transform(const Utf8Decoder(allowMalformed: true))
        .transform(const LineSplitter())
        .listen(
          _lines.add,
          onError: (Object _) {},
          onDone: finished.complete,
          cancelOnError: false,
        );
  }

  @override
  Stream<String> get lines => _lines.stream;

  @override
  Future<int> get exitCode => _process.exitCode;

  /// What is said to the fish goes out one after another: the input takes no
  /// new line while the previous one is still on its way.
  Future<void> _sending = Future.value();

  @override
  void say(String line) {
    _sending = _sending.then((_) async {
      try {
        _process.stdin.writeln(line);
        await _process.stdin.flush();
      } on Object {
        // The input is already closed: the fish is at its end or already gone.
      }
    });
  }

  @override
  void stop() {
    // Ask first, then end. Measured by Nemesus on 20 November 2026: after a
    // hard end the bot still stood as online in Discord for a while. On the
    // line "stop" the fish logs out of Discord and ends by itself. If it does
    // not do so within eight seconds, it is ended. Until 23 November 2026 it
    // was four. Since then the fish says in its Matrix rooms that it is
    // leaving, and takes up to five for that.
    say('stop');
    Timer(const Duration(seconds: 8), _process.kill);
  }
}

/// Where the program was looked for and whether it is found.
class FishLocation {
  const FishLocation({required this.found, required this.checked});

  final String? found;

  /// All places checked, in the order of the search. Shown when nothing was
  /// found, so that the person knows where the program belongs.
  final List<String> checked;
}

/// Looks for the program `rusty-fish`.
///
/// 1. The environment variable RUSTY_FISH_EXE, if set.
/// 2. Next to the own exe: this is how the pair is shipped (see `packaging/`).
/// 3. From the own exe upwards for `target/debug`: the development case, in
///    which the user interface lies deep in the build folder of the repository.
FishLocation locateFish({
  required Map<String, String> environment,
  required String ownExecutable,
  required bool Function(String path) exists,
  bool windows = true,
}) {
  final file = windows ? 'rusty-fish.exe' : 'rusty-fish';
  final sep = windows ? r'\' : '/';
  final checked = <String>[];

  bool hit(String path) {
    checked.add(path);
    return exists(path);
  }

  final fromEnv = environment['RUSTY_FISH_EXE']?.trim() ?? '';
  if (fromEnv.isNotEmpty && hit(fromEnv)) {
    return FishLocation(found: fromEnv, checked: checked);
  }

  var dir = _parent(ownExecutable, sep);
  if (dir != null) {
    final beside = '$dir$sep$file';
    if (hit(beside)) {
      return FishLocation(found: beside, checked: checked);
    }
  }
  while (dir != null) {
    final candidate = '$dir${sep}target${sep}debug$sep$file';
    if (hit(candidate)) {
      return FishLocation(found: candidate, checked: checked);
    }
    dir = _parent(dir, sep);
  }
  return FishLocation(found: null, checked: checked);
}

String? _parent(String path, String sep) {
  final cut = path.lastIndexOf(sep);
  if (cut <= 0) {
    return null;
  }
  return path.substring(0, cut);
}
