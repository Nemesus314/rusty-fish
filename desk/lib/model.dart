// The forms in which the user interface and the program `rusty-fish` exchange
// profiles. The user interface checks none of it itself: valid is what the
// program accepts. That way there is exactly one place that judges settings.

enum Gender { female, male }

Gender? genderFromJson(Object? value) {
  return switch (value) {
    'female' => Gender.female,
    'male' => Gender.male,
    _ => null,
  };
}

String? genderToJson(Gender? gender) => gender?.name;

/// A seat in the room: one channel, one language. Since 20 November 2026 it can
/// be the table of a particular person.
///
/// Nemesus on 20 November 2026 (translated from German): "whether it would not
/// make more sense to set the mother tongue and the neutral language per
/// Discord number. [...] Every Rusty-Fish would translate for the API owner."
/// Every fish reads along at all tables but writes only at those it serves.
class Seat {
  const Seat({
    required this.channel,
    required this.lang,
    this.door = discordDoor,
    this.gender,
    this.owner,
    this.served = true,
  });

  /// The door this table belongs to: Discord or Matrix.
  final String door;

  /// The ID of the channel at this door; at Matrix that of the room.
  final String channel;

  /// The language of the seat. It applies as long as the owner names no mother
  /// tongue.
  final String lang;
  final Gender? gender;

  /// The person whose table this is: their name, as among the people of the
  /// profile, or their ID at the door (see [Person.ref]). If not given, the
  /// seat belongs to nobody in particular, as before 20 November 2026.
  final String? owner;

  /// Whether this fish writes at this table. The program decides that and names
  /// it only in the list of profiles; the window never sends it back. An older
  /// program does not name it: there the fish serves every table.
  final bool served;

  factory Seat.fromJson(Map<String, dynamic> json) => Seat(
    // An older program names no door: then it is Discord.
    door: _text(json['door']) ?? discordDoor,
    channel: '${json['channel'] ?? ''}',
    lang: '${json['lang'] ?? ''}',
    gender: genderFromJson(json['gender']),
    owner: _text(json['owner']),
    served: json['served'] != false,
  );

  /// What is not set does not go out. An older program refuses fields it does
  /// not know, and this way still accepts a profile without the new values.
  Map<String, dynamic> toJson() => {
    // Discord is the door that applies when none is named.
    if (door != discordDoor) 'door': door,
    'channel': channel,
    'lang': lang,
    'gender': genderToJson(gender),
    'owner': ?owner,
  };
}

/// A conversation: several seats that are mirrored to one another.
class Room {
  const Room({
    required this.passThrough,
    required this.contextLines,
    required this.seats,
  });

  final List<String> passThrough;
  final int contextLines;
  final List<Seat> seats;

  factory Room.fromJson(Map<String, dynamic> json) => Room(
    passThrough: _strings(json['pass_through']),
    contextLines: _int(json['context_lines']),
    seats: _maps(json['seats']).map(Seat.fromJson).toList(),
  );

  Map<String, dynamic> toJson() => {
    'pass_through': passThrough,
    'context_lines': contextLines,
    'seats': [for (final seat in seats) seat.toJson()],
  };
}

/// Who writes with which forms, no matter at which seat.
///
/// Since 20 November 2026 mother tongue and neutral languages also belong to
/// the person and no longer only to the channel, as the form already did
/// before.
class Person {
  const Person({
    this.id = '',
    this.matrix = '',
    this.name,
    this.gender,
    this.formality,
    this.lang,
    this.neutral,
    this.invited = false,
  });

  /// The ID at the Discord door. Empty as long as one does not have it yet: a
  /// table can be built for someone before that.
  final String id;

  /// The ID at the Matrix door, for example "@robin:example.org". Empty if
  /// there is none. A person can have one at both doors.
  final String matrix;

  /// The ID of this person at this door.
  String idAt(String door) => door == matrixDoor ? matrix : id;

  /// The name the host gives this person. It is only in the profile and in the
  /// window; neither Discord nor the AI gets it.
  ///
  /// Decided by Nemesus on 21 November 2026: the names he gives belong in the
  /// window, so that one sees at once who a table is built for.
  final String? name;

  /// What the profile points to this person with (at a table, as host): with
  /// their name, otherwise with their ID.
  String get ref => name ?? (id.isNotEmpty ? id : matrix);

  /// Does this name or this ID point to this person?
  bool answersTo(String ref) =>
      ref.isNotEmpty && (name == ref || id == ref || matrix == ref);

  /// The grammatical form. Required until 20 November 2026, optional since
  /// then: whoever only wants to name their mother tongue need not give a form.
  final Gender? gender;

  /// How this person is addressed in what they read at their table:
  /// [familiarFormality] or [respectfulFormality]. If not given, the form of
  /// address follows what was written.
  ///
  /// Since 23 November 2026, for languages that address friends and elders
  /// differently. Nemesus on that day (translated from German): "in Korea you
  /// do talk differently to an older person than to a younger one." A text and
  /// not an enumeration type: a value that this window does not know stays in
  /// place on opening and saving.
  final String? formality;

  /// The mother tongue. At their table, translation goes into it.
  final String? lang;

  /// Languages that stay untranslated for this person. If not given, what is in
  /// the room applies. An empty list is a different statement: for this person
  /// nothing stays untranslated then.
  final List<String>? neutral;

  /// Nemesus on 20 November 2026 (translated from German): "There should also
  /// be the function 'Invite'. And then a tick for who is invited." Whoever the
  /// host invites, the host's fish translates for them at the host's expense.
  final bool invited;

  factory Person.fromJson(Map<String, dynamic> json) {
    final neutral = json['neutral'];
    return Person(
      // Until 21 November 2026 the ID was called `id` in the exchange.
      id: _text(json['discord']) ?? _text(json['id']) ?? '',
      matrix: _text(json['matrix']) ?? '',
      name: _text(json['name']),
      // Until 20 November 2026 this said "?? Gender.female": a missing form
      // silently became the female one. Since the form is optional, a missing
      // value stays a missing value.
      gender: genderFromJson(json['gender']),
      formality: _text(json['formality']),
      lang: _text(json['lang']),
      neutral: neutral is List ? _strings(neutral) : null,
      invited: json['invited'] == true,
    );
  }

  /// What is not set does not go out (see [Seat.toJson]).
  Map<String, dynamic> toJson() => {
    'name': ?name,
    if (id.isNotEmpty) 'discord': id,
    // An older program does not know the field and refuses it. It goes out only
    // when it carries something.
    if (matrix.isNotEmpty) 'matrix': matrix,
    'gender': genderToJson(gender),
    // An older program does not know the field and refuses it. It goes out only
    // when it carries something.
    'formality': ?formality,
    'lang': ?lang,
    'neutral': ?neutral,
    if (invited) 'invited': true,
  };
}

/// For whom this fish translates, as one line for the card.
///
/// The program applies the rule and names it per seat as "served". The window
/// only adds up what the program has said.
String servesText(ProfileDoc doc) {
  final seats = [for (final room in doc.rooms) ...room.seats];
  // A profile from the time before the tables: no seat belongs to anyone, and
  // the fish writes everywhere.
  if (seats.every((seat) => seat.owner == null)) {
    return 'Translates at every table';
  }
  final served = seats.where((seat) => seat.served);
  final host = served.any(doc.ownedByHost);
  // Every guest once, even if several tables belong to them or the profile
  // points to them once with the name and once with the ID.
  final guests = {
    for (final seat in served)
      if (seat.owner != null && !doc.ownedByHost(seat))
        doc.person(seat.owner)?.ref ?? seat.owner!,
  };
  final open = served.where((seat) => seat.owner == null).length;

  // Whoever has a name is named; the others are counted.
  final named = [for (final ref in guests) ?doc.person(ref)?.name];
  final unnamed = guests.length - named.length;
  final people = [
    if (host) 'you',
    ...named,
    if (unnamed == 1) '1 invited guest',
    if (unnamed > 1) '$unnamed invited guests',
  ];
  final tables = open == 1 ? '1 table' : '$open tables';
  if (people.isEmpty) {
    return open == 0 ? 'Translates at no table' : 'Translates at $tables without an owner';
  }
  // "you and Robin", from three on "you, Robin and 1 invited guest".
  final last = people.removeLast();
  final forWhom = 'Translates for ${people.isEmpty ? last : '${people.join(', ')} and $last'}';
  return open == 0 ? forWhom : '$forWhom, and at $tables without an owner';
}

/// The door that applies when none is named.
const discordDoor = 'discord';

/// The second door, since 22 November 2026.
const matrixDoor = 'matrix';

/// The form of address "familiar", as the program calls it.
const familiarFormality = 'familiar';

/// The form of address "respectful", as the program calls it.
const respectfulFormality = 'respectful';

/// The doors this window knows, in the order in which it shows fields.
const knownDoors = [discordDoor, matrixDoor];

/// What a door is called in the window.
String doorLabel(String door) => switch (door) {
  discordDoor => 'Discord',
  matrixDoor => 'Matrix',
  _ => door,
};

/// Can this door encrypt end to end? Discord cannot.
bool doorCanEncrypt(String door) => door == matrixDoor;

/// Which doors a room runs over, and what that means for the encryption: for
/// example "Discord ⇄ Discord · not end-to-end encrypted".
///
/// Decided by Nemesus on 21 November 2026: one must see whether a connection is
/// Matrix with Discord, Discord with Discord or Matrix with Matrix, because
/// Matrix can encrypt and Discord cannot.
///
/// A room is as open as its most open table: what is written at an encrypted
/// table also appears, translated, at the others. And the AI service reads what
/// it translates in any case; the hint on the card says that as well.
String connectionText(Room room) {
  final doors = [for (final seat in room.seats) seat.door];
  final route = doors.map(doorLabel).join(' ⇄ ');
  final open = {
    for (final door in doors)
      if (!doorCanEncrypt(door)) doorLabel(door),
  };
  if (open.isEmpty) {
    return '$route · end-to-end encrypted up to the fish';
  }
  if (open.length == doors.toSet().length) {
    return '$route · not end-to-end encrypted';
  }
  return '$route · not end-to-end encrypted on ${open.join(' and ')}';
}

/// What the line about the connection would keep quiet. It is behind the ⓘ at
/// its end.
const connectionHint =
    'Whoever runs a door that does not encrypt end to end can read what is written there. '
    'The AI service reads every message it translates, whatever the door.';

/// Where the fish sends what it wants translated. The program judges by the
/// address that is really used; the window only shows it.
///
/// Decided by Nemesus on 21 November 2026: the card says where the sentences
/// go.
class AiReach {
  const AiReach({required this.service, required this.place});

  /// The service, as the request for consent also names it: the hostname from
  /// the address.
  final String service;

  /// "this_machine", "own_network" or "outside".
  final String place;

  factory AiReach.fromJson(Map<String, dynamic> json) =>
      AiReach(service: '${json['service'] ?? ''}', place: '${json['place'] ?? ''}');
}

/// Where the fish sends what it wants translated, as one line for the card. For
/// a place this window does not know, nothing: better no statement than a
/// guessed one.
///
/// Until 23 November 2026 this said "AI runs on this PC". That claims more than
/// the fish knows: it knows the address it sends to, not what runs behind it.
/// Decided by Nemesus on that day: word it more honestly.
String? aiPlaceText(AiReach ai) => switch (ai.place) {
  'this_machine' => 'Sends to this PC · ${ai.service}',
  'own_network' => 'Sends to your own network · ${ai.service}',
  'outside' => 'Sends to an outside service · ${ai.service}',
  _ => null,
};

/// What the line cannot prove. It is behind the ⓘ at its end.
const aiPlaceHint =
    'This is where the fish sends what it translates. It goes by the address alone: '
    'what runs behind that address, and whether the model is open source, the fish cannot check.';

/// Tables at which this fish only reads along. There the fish of whoever owns
/// the table writes, or nobody.
String? readOnlyText(ProfileDoc doc) {
  final count = [
    for (final room in doc.rooms)
      for (final seat in room.seats)
        if (!seat.served) seat,
  ].length;
  return switch (count) {
    0 => null,
    1 => '1 table is read only',
    _ => '$count tables are read only',
  };
}

/// What the host allows per day.
class Limits {
  const Limits({
    required this.translationTokensPerDay,
    required this.questionsPerGuestPerDay,
  });

  final int translationTokensPerDay;
  final int questionsPerGuestPerDay;

  factory Limits.fromJson(Map<String, dynamic> json) => Limits(
    translationTokensPerDay: _int(json['translation_tokens_per_day']),
    questionsPerGuestPerDay: _int(json['questions_per_guest_per_day']),
  );

  Map<String, dynamic> toJson() => {
    'translation_tokens_per_day': translationTokensPerDay,
    'questions_per_guest_per_day': questionsPerGuestPerDay,
  };
}

/// The usage of one day, as the fish last saved it.
class Usage {
  const Usage({
    required this.day,
    required this.translationTokens,
    required this.allowedToday,
  });

  final String day;
  final int translationTokens;
  final int allowedToday;

  factory Usage.fromJson(Map<String, dynamic> json) => Usage(
    day: '${json['day'] ?? ''}',
    translationTokens: _int(json['translation_tokens']),
    allowedToday: _int(json['allowed_today']),
  );
}

/// A language the program suggests when one is entered (`languages --json`).
class Language {
  const Language({required this.name, this.also = const []});

  /// The word that goes into the profile: the English name.
  final String name;

  /// Other names under which someone looks for it while typing.
  final List<String> also;

  factory Language.fromJson(Map<String, dynamic> json) {
    final also = json['also'];
    return Language(
      name: '${json['name'] ?? ''}'.trim(),
      also: [
        if (also is List)
          for (final other in also)
            if (other is String && other.trim().isNotEmpty) other.trim(),
      ],
    );
  }
}

/// A suggestion: the language and, if it was found through another name, that
/// name.
typedef LanguageHit = ({String name, String? via});

/// What is shown under a language field when it holds a word that is not
/// exactly a name of the list. `null` if everything is on the list or the
/// program names no list (older version): then there is nothing to say.
///
/// Nemesus on 26 November 2026 (translated from German), after he had added a
/// neutral language to his profile: "Though I wonder what happens if you
/// misspell a language?" Until then nothing happened: the field is free on
/// purpose, a word outside the list was taken as it stood, and nothing said so.
/// In his words (translated) about the hint: "Yes, we will still build that."
///
/// The field stays free. The hint refuses nothing; it only says what happens to
/// the word, and gives the name of the list when exactly one matches.
String? languageHint(List<Language> all, String text, {bool many = false}) {
  if (all.isEmpty) {
    return null;
  }
  final notes = <String>[];
  for (final part in many ? text.split(',') : [text]) {
    final word = part.trim();
    if (word.isEmpty || all.any((language) => language.name == word)) {
      continue;
    }
    final hits = suggestLanguages(all, word);
    notes.add(switch (hits.length) {
      0 =>
        '"$word" is not on the list of languages. It is kept as typed and goes to the AI like that.',
      1 => '"$word" is not the word the fish knows: pick "${hits.single.name}" from the suggestions.',
      _ => '"$word" is not a whole name of the list: click into the field and pick a suggestion.',
    });
  }
  return notes.isEmpty ? null : notes.join(' ');
}

/// The languages that match what was typed. First those whose name begins that
/// way, then those with another name that begins that way ("Deutsch" leads to
/// German), last those in whose name a word begins that way.
///
/// If exactly one name of the list is already there, there is nothing to
/// suggest.
List<LanguageHit> suggestLanguages(List<Language> all, String typed) {
  final exact = typed.trim();
  final start = exact.toLowerCase();
  if (start.isEmpty || all.any((language) => language.name == exact)) {
    return const [];
  }
  final byName = <LanguageHit>[];
  final byOther = <LanguageHit>[];
  final byWord = <LanguageHit>[];
  for (final language in all) {
    final name = language.name.toLowerCase();
    if (name.startsWith(start)) {
      byName.add((name: language.name, via: null));
      continue;
    }
    final other = language.also.where((also) => also.toLowerCase().startsWith(start));
    if (other.isNotEmpty) {
      byOther.add((name: language.name, via: other.first));
    } else if (name.split(RegExp(r'[\s(]+')).any((word) => word.startsWith(start))) {
      byWord.add((name: language.name, via: null));
    }
  }
  return [...byName, ...byOther, ...byWord];
}

/// An AI service, as the program names it (`providers --json`).
///
/// Nemesus on 20 November 2026 (translated from German): "The option to switch
/// AIs in the profile should stay, though." Which services there are and what
/// they are called, the program knows. The window shows its list and invents
/// none of its own.
class Provider {
  const Provider({
    required this.id,
    required this.label,
    required this.baseUrl,
    required this.needsKey,
  });

  /// The ID in the profile and at the same time the name of the key in the
  /// credential store.
  final String id;

  /// What the service is called for people, for example "Grok (xAI)".
  final String label;

  /// The usual address of the service. If it is missing, the profile must name
  /// one.
  final String? baseUrl;

  /// Whether the service does not answer at all without a key. A model of one's
  /// own on one's own computer often needs none.
  final bool needsKey;

  /// Without a usual address the person must give one themselves.
  bool get needsAddress => baseUrl == null;

  factory Provider.fromJson(Map<String, dynamic> json) {
    final id = '${json['id'] ?? ''}';
    final label = json['label'];
    final baseUrl = json['base_url'];
    return Provider(
      id: id,
      label: label is String && label.trim().isNotEmpty ? label : id,
      baseUrl: baseUrl is String && baseUrl.trim().isNotEmpty ? baseUrl : null,
      // In doubt a service needs a key: better to ask for it once too often
      // than to allow a start that is sure to fail.
      needsKey: json['needs_key'] != false,
    );
  }
}

/// The ID that applies when a profile names no service. Profiles from the time
/// before the selection all talked to OpenAI.
const String defaultProviderId = 'openai';

/// What the window shows as long as the program cannot name its services (an
/// older program does not know the call yet). Exactly the one service that
/// existed before the selection, so that the window stays usable.
const List<Provider> fallbackProviders = [
  Provider(
    id: defaultProviderId,
    label: 'ChatGPT (OpenAI)',
    baseUrl: 'https://api.openai.com/v1',
    needsKey: true,
  ),
];

/// A profile, as it is edited and saved.
class ProfileDoc {
  const ProfileDoc({
    required this.name,
    this.provider = defaultProviderId,
    required this.model,
    required this.baseUrl,
    required this.host,
    required this.aiNames,
    required this.limits,
    required this.rooms,
    required this.people,
  });

  final String name;

  /// The ID of the AI service, for example "openai" or "xai".
  final String provider;
  final String model;

  /// A different address. Required for a service without a usual address; the
  /// program checks that.
  final String? baseUrl;
  final String host;
  final List<String> aiNames;
  final Limits limits;
  final List<Room> rooms;
  final List<Person> people;

  /// A new profile: one room with two empty seats, because fewer than two seats
  /// make no conversation. The numbers are the defaults of the fish; it names
  /// its own, should they ever change.
  factory ProfileDoc.blank() => const ProfileDoc(
    name: '',
    model: '',
    baseUrl: null,
    host: '',
    aiNames: [],
    limits: Limits(
      translationTokensPerDay: 100000,
      questionsPerGuestPerDay: 10,
    ),
    rooms: [
      Room(
        // Decided by Nemesus on 20 November 2026: English is pre-filled as the
        // neutral language. It is not presupposed; whoever does not want it
        // empties the field.
        passThrough: ['English'],
        contextLines: 10,
        seats: [
          Seat(channel: '', lang: ''),
          Seat(channel: '', lang: ''),
        ],
      ),
    ],
    people: [],
  );

  factory ProfileDoc.fromJson(Map<String, dynamic> json) {
    final baseUrl = json['base_url'];
    final provider = json['provider'];
    return ProfileDoc(
      name: '${json['name'] ?? ''}',
      // If the value is missing (an older program does not know it), OpenAI
      // applies.
      provider: provider is String && provider.trim().isNotEmpty
          ? provider.trim()
          : defaultProviderId,
      model: '${json['model'] ?? ''}',
      baseUrl: baseUrl is String && baseUrl.trim().isNotEmpty ? baseUrl : null,
      host: '${json['host'] ?? ''}',
      aiNames: _strings(json['ai_names']),
      limits: Limits.fromJson(_map(json['limits'])),
      rooms: _maps(json['rooms']).map(Room.fromJson).toList(),
      people: _maps(json['people']).map(Person.fromJson).toList(),
    );
  }

  Map<String, dynamic> toJson() => {
    'name': name,
    'provider': provider,
    'model': model,
    'base_url': baseUrl,
    'host': host,
    'ai_names': aiNames,
    'limits': limits.toJson(),
    'rooms': [for (final room in rooms) room.toJson()],
    'people': [for (final person in people) person.toJson()],
  };

  /// The person this name or this ID points to, if the profile names them.
  Person? person(String? ref) {
    if (ref == null || ref.isEmpty) {
      return null;
    }
    for (final person in people) {
      if (person.answersTo(ref)) {
        return person;
      }
    }
    return null;
  }

  /// The doors at which this profile has tables. Since 23 November 2026 there
  /// can be several, even in one room.
  Set<String> get doors => {
    for (final room in rooms)
      for (final seat in room.seats) seat.door,
  };

  /// The first door of this profile: that of its first table.
  String get door {
    for (final room in rooms) {
      for (final seat in room.seats) {
        return seat.door;
      }
    }
    return discordDoor;
  }

  /// Is this person the host? The profile names the host with their name or
  /// with their ID.
  bool isHost(Person person) => person.answersTo(host);

  /// Does this table belong to the host?
  bool ownedByHost(Seat seat) {
    final owner = seat.owner;
    if (owner == null || host.isEmpty) {
      return false;
    }
    if (owner == host) {
      return true;
    }
    final who = person(owner);
    return who != null && isHost(who);
  }

  /// A table as a short text for the card: who it is built for and which
  /// language is read there, for example "Robin · Russian". Without a name only
  /// the language.
  String tableText(Seat seat) {
    final name = person(seat.owner)?.name;
    final lang = languageAt(seat);
    return name == null ? lang : '$name · $lang';
  }

  /// Which language is translated into at this table: the mother tongue of the
  /// owner, otherwise the language of the seat. That is how the program applies
  /// it; the window only shows it.
  String languageAt(Seat seat) => person(seat.owner)?.lang ?? seat.lang;

  ProfileDoc renamed(String newName) => ProfileDoc(
    name: newName,
    provider: provider,
    model: model,
    baseUrl: baseUrl,
    host: host,
    aiNames: aiNames,
    limits: limits,
    rooms: rooms,
    people: people,
  );
}

/// An entry of the overview. A broken profile has no [doc], but an error text
/// from the program instead.
class ProfileEntry {
  const ProfileEntry({
    required this.name,
    required this.path,
    required this.ok,
    required this.error,
    required this.doc,
    required this.usage,
    required this.running,
    this.ai,
  });

  /// Where the sentences go. An older program does not say; then the card shows
  /// nothing about it instead of assuming something.
  final AiReach? ai;

  final String name;
  final String path;
  final bool ok;
  final String? error;
  final ProfileDoc? doc;
  final Usage? usage;
  final bool running;

  factory ProfileEntry.fromJson(Map<String, dynamic> json) {
    final ok = json['ok'] == true;
    final usage = json['usage'];
    final error = json['error'];
    final ai = json['ai'];
    return ProfileEntry(
      ai: ai is Map ? AiReach.fromJson(_map(ai)) : null,
      name: '${json['name'] ?? ''}',
      path: '${json['path'] ?? ''}',
      ok: ok,
      error: error is String ? error : null,
      doc: ok ? ProfileDoc.fromJson(json) : null,
      usage: usage is Map ? Usage.fromJson(_map(usage)) : null,
      running: json['running'] == true,
    );
  }
}

class ProfileList {
  const ProfileList({required this.dir, required this.profiles});

  final String dir;
  final List<ProfileEntry> profiles;

  factory ProfileList.fromJson(Map<String, dynamic> json) => ProfileList(
    dir: '${json['dir'] ?? ''}',
    profiles: _maps(json['profiles']).map(ProfileEntry.fromJson).toList(),
  );
}

/// A deleted profile in the trash of the program.
class Trashed {
  const Trashed({
    required this.id,
    required this.name,
    required this.deleted,
    required this.state,
  });

  /// What the program recognises the entry by: name and time.
  final String id;

  /// What the profile was called.
  final String name;

  /// When it was deleted, for example "2026-11-20 07:01:02 UTC".
  final String deleted;

  /// Whether what the fish remembered for it is there too.
  final bool state;

  factory Trashed.fromJson(Map<String, dynamic> json) => Trashed(
    id: '${json['id'] ?? ''}',
    name: '${json['name'] ?? ''}',
    deleted: '${json['deleted'] ?? ''}',
    state: json['state'] == true,
  );
}

/// The trash, as the program lists it (`profile trash --json`): the most
/// recently deleted first.
class Trash {
  const Trash({required this.dir, required this.deleted});

  final String dir;
  final List<Trashed> deleted;

  factory Trash.fromJson(Map<String, dynamic> json) => Trash(
    dir: '${json['dir'] ?? ''}',
    deleted: _maps(json['deleted']).map(Trashed.fromJson).toList(),
  );
}

/// The entry of the credential store under which the token of the bot is
/// stored. The keys of the AI services are stored under the ID of their service
/// ([Provider.id]).
const String botTokenEntry = 'discord';

/// What the token of the bot is called in its window.
const String botTokenLabel = 'Discord bot token';

/// What the indicator of the token in the title bar is called: after the door
/// it belongs to, like "Matrix" next to it. Until 23 November 2026 it said "Bot
/// token" there; since there are two doors, that no longer said what it belongs
/// to (Nemesus on that day, translated from German: "Discord: stored is good").
const String discordChipLabel = 'Discord';

/// The entry of the credential store under which the access to the Matrix
/// account of the fish is stored. It comes into being on login and is never
/// pasted.
const String matrixEntry = 'matrix';

/// Whether and as whom the fish is logged in at Matrix
/// (`matrix status --json`). The ID of the account and the address of the
/// server are no secrets.
class MatrixStatus {
  const MatrixStatus({
    required this.loggedIn,
    this.user,
    this.homeserver,
    this.device,
    this.deviceNote,
  });

  final bool loggedIn;
  final String? user;
  final String? homeserver;

  /// What the server shows about the device of the fish when it was asked
  /// (`--ask`): [deviceVerified], [deviceUnverified], [deviceRefused] or
  /// [deviceUnknown]. Without the question, or from an older program: nothing.
  final String? device;

  /// Why it could not be settled, in the wording of the program.
  final String? deviceNote;

  factory MatrixStatus.fromJson(Map<String, dynamic> json) => MatrixStatus(
    loggedIn: json['logged_in'] == true,
    user: _text(json['user']),
    homeserver: _text(json['homeserver']),
    device: _text(json['device']),
    deviceNote: _text(json['device_note']),
  );
}

/// The account has countersigned the device of the fish.
const String deviceVerified = 'verified';

/// The server shows the device without a valid signature of the account.
const String deviceUnverified = 'unverified';

/// The server no longer accepts the stored access.
const String deviceRefused = 'refused';

/// The server could not be asked.
const String deviceUnknown = 'unknown';

/// Which secrets are in the credential store of the system. The values
/// themselves never come back into the user interface.
///
/// Until 20 November 2026 there were exactly two secrets, the one AI key and
/// the token. Since every profile can choose its service, every service has its
/// own key. An entry that the program does not name counts as not stored.
class KeyStatus {
  const KeyStatus(this.stored);

  final Map<String, bool> stored;

  bool has(String entry) => stored[entry] == true;

  bool get discord => has(botTokenEntry);

  /// Whether the fish is logged in at its Matrix account. An older program does
  /// not name the entry: then it counts as not logged in.
  bool get matrix => has(matrixEntry);

  factory KeyStatus.fromJson(Map<String, dynamic> json) =>
      KeyStatus({for (final item in json.entries) item.key: item.value == true});
}

/// What the program reports after it has written an envelope
/// (`envelope write --json`): the file with all profiles, the bot token and the
/// AI keys, sealed with a password.
class EnvelopeWritten {
  const EnvelopeWritten({
    required this.profiles,
    required this.secrets,
    this.matrixLeftOut = false,
    this.running = false,
  });

  /// How many profiles are in it.
  final int profiles;

  /// The entries of the secrets in it, as the credential store names them.
  final List<String> secrets;

  /// The fish is logged in at Matrix, and this access does not travel along.
  final bool matrixLeftOut;

  /// The fish was running while it was written: what it learns since then is
  /// not in it.
  final bool running;

  factory EnvelopeWritten.fromJson(Map<String, dynamic> json) => EnvelopeWritten(
    profiles: _int(json['profiles']),
    secrets: _strings(json['secrets']),
    matrixLeftOut: json['matrix_left_out'] == true,
    running: json['running'] == true,
  );
}

/// Something that was refused on reading, with the program's reason.
typedef Refused = ({String name, String why});

/// What the program reports after it has read an envelope
/// (`envelope read --json`). Nothing that was already here was replaced.
class EnvelopeRead {
  const EnvelopeRead({
    this.created = const [],
    this.refused = const [],
    this.stored = const [],
    this.same = const [],
    this.secretsRefused = const [],
  });

  /// The profiles that are there now.
  final List<String> created;

  /// The refused profiles.
  final List<Refused> refused;

  /// The secrets that were stored, by their entries.
  final List<String> stored;

  /// The secrets that were already here exactly the same.
  final List<String> same;

  /// The refused secrets: a different one was already here.
  final List<Refused> secretsRefused;

  factory EnvelopeRead.fromJson(Map<String, dynamic> json) {
    List<Refused> refused(Object? list) => [
      for (final item in _maps(list)) (name: '${item['name'] ?? ''}', why: '${item['why'] ?? ''}'),
    ];
    final secrets = _map(json['secrets']);
    return EnvelopeRead(
      created: _strings(json['created']),
      refused: refused(json['refused']),
      stored: _strings(secrets['stored']),
      same: _strings(secrets['same']),
      secretsRefused: refused(secrets['refused']),
    );
  }
}

/// Profile names, as the program accepts them. The user interface checks that
/// only to give the hint already while typing; it is the program that decides.
final RegExp profileNamePattern = RegExp(r'^[a-z0-9_-]{1,40}$');

/// 3231 becomes "3,231". English notation, like all texts of the user
/// interface.
String groupThousands(int value) {
  final digits = value.abs().toString();
  final out = StringBuffer(value < 0 ? '-' : '');
  for (var i = 0; i < digits.length; i++) {
    if (i > 0 && (digits.length - i) % 3 == 0) {
      out.write(',');
    }
    out.write(digits[i]);
  }
  return out.toString();
}

int _int(Object? value) => switch (value) {
  int v => v,
  num v => v.toInt(),
  String v => int.tryParse(v) ?? 0,
  _ => 0,
};

/// A text or nothing. An empty text is not a value.
String? _text(Object? value) =>
    value is String && value.trim().isNotEmpty ? value.trim() : null;

List<String> _strings(Object? value) =>
    value is List ? [for (final item in value) '$item'] : const [];

Map<String, dynamic> _map(Object? value) =>
    value is Map ? value.map((key, item) => MapEntry('$key', item)) : const {};

List<Map<String, dynamic>> _maps(Object? value) =>
    value is List ? [for (final item in value) _map(item)] : const [];
