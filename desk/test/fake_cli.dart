// A fake in place of the program `rusty-fish`. The tests of the window need
// neither the program nor Discord nor Matrix nor a key.

import 'dart:async';

import 'package:rusty_fish_desk/cli.dart';
import 'package:rusty_fish_desk/model.dart';

class FakeRun implements FishRun {
  final _lines = StreamController<String>.broadcast();
  final _exit = Completer<int>();
  bool stopped = false;

  void emit(String line) => _lines.add(line);

  void end(int code) {
    if (!_exit.isCompleted) {
      _exit.complete(code);
    }
  }

  @override
  Stream<String> get lines => _lines.stream;

  @override
  Future<int> get exitCode => _exit.future;

  /// What the window said to the running fish, line by line.
  final List<String> said = [];

  @override
  void say(String line) => said.add(line);

  @override
  void stop() {
    stopped = true;
    end(-1);
  }
}

/// The services, as the program names them.
const fakeProviders = [
  Provider(
    id: 'openai',
    label: 'ChatGPT (OpenAI)',
    baseUrl: 'https://api.openai.com/v1',
    needsKey: true,
  ),
  Provider(
    id: 'xai',
    label: 'Grok (xAI)',
    baseUrl: 'https://api.x.ai/v1',
    needsKey: true,
  ),
  Provider(
    id: 'google',
    label: 'Gemini (Google)',
    baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai',
    needsKey: true,
  ),
  Provider(
    id: 'anthropic',
    label: 'Claude (Anthropic)',
    baseUrl: 'https://api.anthropic.com/v1',
    needsKey: true,
  ),
  Provider(
    id: 'custom',
    label: 'Own model or other service',
    baseUrl: null,
    needsKey: false,
  ),
];

/// An excerpt of the language list, as the program names it.
const fakeLanguages = [
  Language(name: 'Brazilian Portuguese', also: ['Brasilianisch']),
  Language(name: 'Cantonese', also: ['Kantonesisch']),
  Language(name: 'English', also: ['Englisch']),
  Language(name: 'German', also: ['Deutsch']),
  Language(name: 'Kannada'),
  Language(name: 'Korean', also: ['Koreanisch', '한국어']),
  Language(name: 'Mandarin', also: ['Chinesisch', 'Chinese']),
  Language(name: 'Portuguese', also: ['Portugiesisch']),
  Language(name: 'Russian', also: ['Russisch']),
  Language(name: 'Simplified Chinese'),
];

class FakeCli implements FishCli {
  FakeCli({
    required this.entries,
    this.keys = const KeyStatus({'openai': true, 'discord': false}),
  });

  List<ProfileEntry> entries;
  KeyStatus keys;

  String? saveError;
  String? runError;

  /// Set: the program does not know the call `providers` (older version).
  String? providersError;
  List<Provider> providerList = fakeProviders;

  /// Set: the program does not know the call `languages` (older version).
  String? languagesError;
  List<Language> languageList = fakeLanguages;
  List<String> modelList = ['alpha-model', 'beta-model'];

  final saved = <ProfileDoc>[];
  final deleted = <String>[];
  final secrets = <String, String>{};
  final forgotten = <String>[];
  final started = <String>[];

  /// With which service and which address models were asked for.
  final modelRequests = <({String? provider, String? baseUrl})>[];
  FakeRun? lastRun;

  @override
  Future<ProfileList> listProfiles() async =>
      ProfileList(dir: r'C:\fish\profiles', profiles: List.of(entries));

  @override
  Future<ProfileDoc> showProfile(String name) async {
    for (final entry in entries) {
      if (entry.name == name && entry.doc != null) {
        return entry.doc!;
      }
    }
    throw CliException('profile $name not found');
  }

  @override
  Future<void> saveProfile(ProfileDoc doc) async {
    final error = saveError;
    if (error != null) {
      throw CliException(error);
    }
    saved.add(doc);
    entries = [
      for (final entry in entries)
        if (entry.name != doc.name) entry,
      entryOf(doc),
    ];
  }

  /// What is in the trash, the newest first, and the profiles that go with it.
  final trashed = <Trashed>[];
  final _inTrash = <String, ProfileEntry>{};
  final restored = <String>[];
  final erased = <String>[];

  /// Set: the program does not know the trash (older version).
  String? trashError;

  @override
  Future<Trash> trash() async {
    final error = trashError;
    if (error != null) {
      throw CliException(error);
    }
    return Trash(dir: r'C:\fish\profiles\trash', deleted: List.of(trashed));
  }

  @override
  Future<String> restoreProfile(String id, {String? name}) async {
    final entry = _inTrash[id];
    if (entry == null) {
      throw CliException('there is nothing named "$id" in the trash');
    }
    final back = name ?? entry.name;
    if (entries.any((other) => other.name == back)) {
      throw CliException(
        'a profile named "$back" already exists; put this one back under another name',
      );
    }
    _inTrash.remove(id);
    trashed.removeWhere((item) => item.id == id);
    restored.add(back);
    final doc = entry.doc;
    entries = [...entries, if (doc != null) entryOf(doc.renamed(back)) else entry];
    return back;
  }

  @override
  Future<void> eraseProfile(String id) async {
    if (_inTrash.remove(id) == null) {
      throw CliException('there is nothing named "$id" in the trash');
    }
    trashed.removeWhere((item) => item.id == id);
    erased.add(id);
  }

  @override
  Future<void> deleteProfile(String name) async {
    deleted.add(name);
    for (final entry in entries.where((entry) => entry.name == name)) {
      final id = '$name-20261123-12000${trashed.length}';
      _inTrash[id] = entry;
      trashed.insert(
        0,
        Trashed(id: id, name: name, deleted: '2026-11-23 12:00:0${trashed.length} UTC', state: true),
      );
    }
    entries = [
      for (final entry in entries)
        if (entry.name != name) entry,
    ];
  }

  @override
  Future<KeyStatus> keyStatus() async => keys;

  @override
  Future<List<Provider>> providers() async {
    final error = providersError;
    if (error != null) {
      throw CliException(error);
    }
    return providerList;
  }

  @override
  Future<List<Language>> languages() async {
    final error = languagesError;
    if (error != null) {
      throw CliException(error);
    }
    return languageList;
  }

  @override
  Future<void> setKey(String entry, String value) async {
    secrets[entry] = value;
    keys = KeyStatus({...keys.stored, entry: true});
  }

  @override
  Future<void> forgetKey(String entry) async {
    forgotten.add(entry);
    secrets.remove(entry);
    keys = KeyStatus({...keys.stored, entry: false});
  }

  @override
  Future<List<String>> models({String? provider, String? baseUrl}) async {
    modelRequests.add((provider: provider, baseUrl: baseUrl));
    return modelList;
  }

  @override
  Future<FishRun> runAll() async {
    final error = runError;
    if (error != null) {
      throw CliException(error);
    }
    runs++;
    return lastRun = FakeRun();
  }

  /// How often the window started a fish.
  int runs = 0;

  /// Whether, and as whom, the fish is logged in to Matrix.
  MatrixStatus matrix = const MatrixStatus(loggedIn: false);

  /// Set: the program does not know the calls for Matrix (older version).
  String? matrixUnknown;

  /// Set: the program refuses the login, with this reason.
  String? matrixLoginError;

  /// What the window logged the fish in with. The password is here only so
  /// that a test can see that it arrived; it is not a real one.
  final matrixLogins = <({String user, String password})>[];

  /// The recovery key of each login, empty if none came.
  final matrixRecoveries = <String>[];
  int matrixLogouts = 0;

  /// What the server shows about the fish's device when the window asks for
  /// it. If not given, the program says nothing about it (older version).
  String? matrixDevice;

  /// How often the window had the server asked about the device.
  int matrixAsks = 0;

  @override
  Future<MatrixStatus> matrixStatus({bool ask = false}) async {
    final unknown = matrixUnknown;
    if (unknown != null) {
      throw CliException(unknown);
    }
    if (ask && matrix.loggedIn) {
      matrixAsks++;
      return MatrixStatus(
        loggedIn: true,
        user: matrix.user,
        homeserver: matrix.homeserver,
        device: matrixDevice,
      );
    }
    return matrix;
  }

  @override
  Future<String> matrixLogin(String user, String password, {String recovery = ''}) async {
    final error = matrixLoginError;
    if (error != null) {
      throw CliException(error);
    }
    matrixLogins.add((user: user, password: password));
    matrixRecoveries.add(recovery);
    matrix = MatrixStatus(loggedIn: true, user: user, homeserver: 'https://matrix.example.org/');
    keys = KeyStatus({...keys.stored, matrixEntry: true});
    return 'Logged in to Matrix as $user at https://matrix.example.org/.\n'
        'Note: the device could not be cross-signed (not allowed).\n';
  }

  @override
  Future<String> matrixLogout() async {
    matrixLogouts++;
    matrix = const MatrixStatus(loggedIn: false);
    keys = KeyStatus({...keys.stored, matrixEntry: false});
    return 'Logged out of Matrix. The device store is empty.\n';
  }

  /// What the window called to write an envelope: where to, and the two
  /// passwords typed.
  final envelopesWritten = <({String path, String password, String again})>[];

  /// What the window called to read one in.
  final envelopesRead = <({String path, String password})>[];

  /// Set: the program refuses to write and gives this reason.
  String? envelopeWriteError;

  /// Set: the program refuses to read, for instance because of the password.
  String? envelopeReadError;

  /// What the program reports after writing.
  EnvelopeWritten envelopeWritten = const EnvelopeWritten(profiles: 2, secrets: ['discord', 'openai']);

  /// What the program reports after reading. The profiles taken are in the
  /// list afterwards, as with the real program.
  EnvelopeRead envelopeRead = const EnvelopeRead();

  @override
  Future<EnvelopeWritten> writeEnvelope(String path, String password, String again) async {
    envelopesWritten.add((path: path, password: password, again: again));
    final error = envelopeWriteError;
    if (error != null) {
      throw CliException(error);
    }
    return envelopeWritten;
  }

  @override
  Future<EnvelopeRead> readEnvelope(String path, String password) async {
    envelopesRead.add((path: path, password: password));
    final error = envelopeReadError;
    if (error != null) {
      throw CliException(error);
    }
    for (final name in envelopeRead.created) {
      entries.add(entryOf(docOf(name)));
    }
    keys = KeyStatus({
      ...keys.stored,
      for (final entry in envelopeRead.stored) entry: true,
    });
    return envelopeRead;
  }

  /// Set: the program does not know the call `guide` (older version).
  String? guideError;

  @override
  Future<String> guide() async {
    final error = guideError;
    if (error != null) {
      throw CliException(error);
    }
    return '# Rusty Fish: what it is\n';
  }

  /// Set: the program cannot name the link, with this reason.
  String? inviteError;

  @override
  Future<String> inviteLink() async {
    final error = inviteError;
    if (error != null) {
      throw CliException(error);
    }
    return 'https://discord.com/oauth2/authorize?client_id=42&scope=bot&permissions=536939520';
  }
}

/// A valid profile with two seats.
ProfileDoc docOf(
  String name, {
  String provider = 'openai',
  String? baseUrl,
  List<String> aiNames = const [],
  List<Person> people = const [],
  List<Seat>? seats,
}) {
  return ProfileDoc(
    name: name,
    provider: provider,
    model: 'some-model',
    baseUrl: baseUrl,
    host: '100',
    aiNames: aiNames,
    limits: const Limits(
      translationTokensPerDay: 100000,
      questionsPerGuestPerDay: 10,
    ),
    rooms: [
      Room(
        passThrough: const ['English'],
        contextLines: 10,
        // If not given: two seats without an owner, like a profile from the time
        // before the language was tied to the person.
        seats:
            seats ??
            const [
              Seat(channel: '111', lang: 'German', gender: Gender.male),
              Seat(channel: '222', lang: 'Russian', gender: Gender.female),
            ],
      ),
    ],
    people: people,
  );
}

/// Host 100 (German) and guest 200 (Russian), each with a table of their own.
/// [guestInvited] and [guestServed] belong together: the program serves the
/// table of a guest only if the guest is invited.
ProfileDoc tablesDoc(String name, {bool guestInvited = true, bool? guestServed}) {
  return docOf(
    name,
    people: [
      const Person(id: '100', gender: Gender.male, lang: 'German'),
      Person(
        id: '200',
        gender: Gender.female,
        lang: 'Russian',
        neutral: const ['English'],
        invited: guestInvited,
      ),
    ],
    seats: [
      const Seat(channel: '111', lang: 'German', owner: '100'),
      Seat(
        channel: '222',
        lang: 'Russian',
        owner: '200',
        served: guestServed ?? guestInvited,
      ),
    ],
  );
}

ProfileEntry entryOf(ProfileDoc doc, {Usage? usage, bool running = false, AiReach? ai}) {
  return ProfileEntry(
    ai: ai,
    name: doc.name,
    path: 'C:\\fish\\profiles\\${doc.name}.toml',
    ok: true,
    error: null,
    doc: doc,
    usage: usage,
    running: running,
  );
}

ProfileEntry brokenEntry(String name, String error) {
  return ProfileEntry(
    name: name,
    path: 'C:\\fish\\profiles\\$name.toml',
    ok: false,
    error: error,
    doc: null,
    usage: null,
    running: false,
  );
}
