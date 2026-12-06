// The interplay with the real program `rusty-fish`.
//
// Runs only if both environment variables are set:
//   RUSTY_FISH_EXE   the program
//   RUSTY_FISH_HOME  a throwaway folder
// The throwaway folder is mandatory, so that this test never touches real
// profiles. Secrets are only asked about, never set or deleted, and no fish
// is started that could log in to Discord.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rusty_fish_desk/cli.dart';
import 'package:rusty_fish_desk/model.dart';

void main() {
  final exe = Platform.environment['RUSTY_FISH_EXE'];
  final home = Platform.environment['RUSTY_FISH_HOME'];
  final skip = (exe == null || home == null)
      ? 'needs RUSTY_FISH_EXE and RUSTY_FISH_HOME (a throwaway folder)'
      : null;

  ProfileDoc profile(String name) => ProfileDoc(
    name: name,
    model: 'some-model',
    baseUrl: null,
    host: '42',
    aiNames: const ['Fish', 'Фиш'],
    limits: const Limits(
      translationTokensPerDay: 5000,
      questionsPerGuestPerDay: 3,
    ),
    rooms: const [
      Room(
        passThrough: ['English'],
        contextLines: 4,
        seats: [
          Seat(channel: '7', lang: 'German', gender: Gender.male),
          Seat(channel: '8', lang: 'Russian'),
        ],
      ),
    ],
    people: const [Person(id: '9', gender: Gender.female)],
  );

  test('save, list, show and delete go through the real program', () async {
    final cli = ProcessFishCli(exe!);
    const name = 'desk-probe';
    final doc = profile(name);

    await cli.saveProfile(doc);
    final listed = (await cli.listProfiles()).profiles.firstWhere(
      (entry) => entry.name == name,
    );
    expect(listed.ok, isTrue);
    expect(listed.running, isFalse);
    expect(listed.doc!.toJson(), doc.toJson());

    final shown = await cli.showProfile(name);
    expect(shown.toJson(), doc.toJson());

    await cli.deleteProfile(name);
    final after = await cli.listProfiles();
    expect(after.profiles.where((entry) => entry.name == name), isEmpty);
  }, skip: skip);

  // Since 23 November 2026: the trash. A deleted profile comes back with
  // everything the fish has remembered, or it is erased for good.
  test('a deleted profile comes back from the trash, or is erased for good', () async {
    final cli = ProcessFishCli(exe!);
    const name = 'desk-probe-trash';
    final doc = profile(name);
    // Leftovers of an earlier, aborted run should not get in the way.
    try {
      await cli.deleteProfile(name);
    } on CliException {
      // There was none.
    }
    final before = (await cli.trash()).deleted.where((entry) => entry.name == name).length;

    await cli.saveProfile(doc);
    // What the fish has remembered lies next to the profile.
    final sep = Platform.pathSeparator;
    final state = File('${home!}${sep}profiles$sep$name.state.json');
    state.writeAsStringSync('{"consented":["7"]}');
    await cli.deleteProfile(name);
    expect((await cli.listProfiles()).profiles.where((entry) => entry.name == name), isEmpty);

    var trash = await cli.trash();
    expect(trash.dir, endsWith('trash'));
    final entry = trash.deleted.firstWhere((entry) => entry.name == name);
    expect(entry.id, startsWith('$name-'));
    expect(entry.deleted, endsWith('UTC'));
    expect(entry.state, isTrue);

    // Putting back: under the old name, with the state.
    expect(await cli.restoreProfile(entry.id), name);
    expect((await cli.showProfile(name)).toJson(), doc.toJson());
    expect(state.readAsStringSync(), '{"consented":["7"]}');
    trash = await cli.trash();
    expect(trash.deleted.where((entry) => entry.name == name).length, before);

    // Delete once more. A profile of the same name that exists again in the
    // meantime is not replaced when putting back.
    await cli.deleteProfile(name);
    await cli.saveProfile(doc);
    final again = (await cli.trash()).deleted.firstWhere((entry) => entry.name == name);
    await expectLater(
      cli.restoreProfile(again.id),
      throwsA(isA<CliException>().having((e) => e.message, 'message', contains('already exists'))),
    );
    // Under another name it works.
    expect(await cli.restoreProfile(again.id, name: '$name-2'), '$name-2');
    expect((await cli.showProfile('$name-2')).rooms.single.seats.first.channel, '7');

    // Erasing for good: after that the entry is gone, and not a second time.
    await cli.deleteProfile('$name-2');
    final last = (await cli.trash()).deleted.firstWhere((entry) => entry.name == '$name-2');
    await cli.eraseProfile(last.id);
    expect((await cli.trash()).deleted.where((entry) => entry.id == last.id), isEmpty);
    await expectLater(
      cli.eraseProfile(last.id),
      throwsA(isA<CliException>().having((e) => e.message, 'message', contains('in the trash'))),
    );
    // A saved profile is not an entry of the trash.
    await expectLater(
      cli.eraseProfile(name),
      throwsA(isA<CliException>().having((e) => e.message, 'message', contains('no entry'))),
    );
    expect((await cli.showProfile(name)).toJson(), doc.toJson());
    await cli.deleteProfile(name);
  }, skip: skip);

  // Since 23 November 2026: how a person is addressed.
  test('the formality of a person goes through the real program and back', () async {
    final cli = ProcessFishCli(exe!);
    const name = 'desk-probe-formality';
    const doc = ProfileDoc(
      name: name,
      model: 'some-model',
      baseUrl: null,
      host: 'Nemo',
      aiNames: [],
      limits: Limits(translationTokensPerDay: 5000, questionsPerGuestPerDay: 3),
      rooms: [
        Room(
          passThrough: ['English'],
          contextLines: 4,
          seats: [
            Seat(channel: '7', lang: 'German', owner: 'Nemo'),
            Seat(channel: '8', lang: 'Korean', owner: 'Mina'),
          ],
        ),
      ],
      people: [
        Person(name: 'Nemo', id: '42'),
        Person(name: 'Mina', id: '9', formality: respectfulFormality, invited: true),
      ],
    );
    try {
      await cli.saveProfile(doc);
      final shown = await cli.showProfile(name);
      expect(shown.toJson(), doc.toJson());
      expect(shown.people.map((person) => person.formality), [null, 'respectful']);
      // A word the program does not know it refuses, and says what works.
      const wrong = ProfileDoc(
        name: name,
        model: 'some-model',
        baseUrl: null,
        host: '42',
        aiNames: [],
        limits: Limits(translationTokensPerDay: 5000, questionsPerGuestPerDay: 3),
        rooms: [
          Room(
            passThrough: [],
            contextLines: 4,
            seats: [Seat(channel: '7', lang: 'German'), Seat(channel: '8', lang: 'Korean')],
          ),
        ],
        people: [Person(id: '9', formality: 'older')],
      );
      await expectLater(
        cli.saveProfile(wrong),
        throwsA(
          isA<CliException>().having(
            (e) => e.message,
            'message',
            allOf(contains('formality'), contains('"familiar" or "respectful"')),
          ),
        ),
      );
      expect((await cli.showProfile(name)).toJson(), doc.toJson());
    } finally {
      await cli.deleteProfile(name);
    }
  }, skip: skip);

  test('what the program refuses comes back in its own words', () async {
    final cli = ProcessFishCli(exe!);
    const oneSeat = ProfileDoc(
      name: 'desk-probe-bad',
      model: 'some-model',
      baseUrl: null,
      host: '42',
      aiNames: [],
      limits: Limits(translationTokensPerDay: 1, questionsPerGuestPerDay: 1),
      rooms: [
        Room(
          passThrough: [],
          contextLines: 1,
          seats: [Seat(channel: '7', lang: 'German')],
        ),
      ],
      people: [],
    );
    await expectLater(
      cli.saveProfile(oneSeat),
      throwsA(
        isA<CliException>().having(
          (e) => e.message,
          'message',
          allOf(contains('two seats'), isNot(startsWith('rusty-fish: '))),
        ),
      ),
    );
    final list = await cli.listProfiles();
    expect(list.profiles.where((entry) => entry.name == 'desk-probe-bad'), isEmpty);
  }, skip: skip);

  test('the key status says only yes or no', () async {
    final cli = ProcessFishCli(exe!);
    final status = await cli.keyStatus();
    expect(status.stored.keys, containsAll(['openai', 'discord']));
    expect(status.stored.values, everyElement(isA<bool>()));
  }, skip: skip);

  // The three tests that follow need a program that already knows the choice
  // of the AI service. An older one is recognised and skipped, so that this
  // test does not fail on a version the window has to cope with.
  Future<List<Provider>?> listedProviders(ProcessFishCli cli) async {
    try {
      return await cli.providers();
    } on CliException {
      return null;
    }
  }

  test('the program names its AI services', () async {
    final cli = ProcessFishCli(exe!);
    final providers = await listedProviders(cli);
    if (providers == null) {
      markTestSkipped('this rusty-fish does not know `providers` yet');
      return;
    }
    expect(providers.map((p) => p.id), containsAll(['openai', 'custom']));
    final custom = providers.firstWhere((p) => p.id == 'custom');
    expect(custom.needsAddress, isTrue);
    final status = await cli.keyStatus();
    // For every service the store says yes or no.
    for (final provider in providers) {
      expect(status.stored.containsKey(provider.id), isTrue, reason: provider.id);
    }
  }, skip: skip);

  test('the program names the languages it suggests', () async {
    final cli = ProcessFishCli(exe!);
    final List<Language> languages;
    try {
      languages = await cli.languages();
    } on CliException {
      markTestSkipped('this rusty-fish does not know `languages` yet');
      return;
    }
    // What someone types leads to the word the fish reads; also through names
    // in another script, which have to come through the pipe intact.
    List<String> names(String typed) => [
      for (final hit in suggestLanguages(languages, typed)) hit.name,
    ];
    expect(names('Ko'), ['Korean']);
    expect(names('Deutsch'), ['German']);
    expect(names('한국어'), ['Korean']);
    expect(names('Thai'), isEmpty, reason: 'already a listed name');
    expect(languages.map((language) => language.name), containsAll(['English', 'Russian']));
  }, skip: skip);

  test('the program hands out its own description', () async {
    final cli = ProcessFishCli(exe!);
    final String text;
    try {
      text = await cli.guide();
    } on CliException {
      markTestSkipped('this rusty-fish does not know `guide` yet');
      return;
    }
    expect(text, startsWith('# Rusty Fish'));
    expect(text.trimRight(), matches(RegExp(r'rusty-fish \d+\.\d+\.\d+\.$')));
  }, skip: skip);

  test('the chosen service goes through the real program and back', () async {
    final cli = ProcessFishCli(exe!);
    final providers = await listedProviders(cli);
    if (providers == null) {
      markTestSkipped('this rusty-fish does not know `providers` yet');
      return;
    }
    const name = 'desk-probe-service';
    const doc = ProfileDoc(
      name: name,
      provider: 'custom',
      model: 'local-model',
      baseUrl: 'http://localhost:11434/v1',
      host: '42',
      aiNames: [],
      limits: Limits(translationTokensPerDay: 5000, questionsPerGuestPerDay: 3),
      rooms: [
        Room(
          passThrough: [],
          contextLines: 2,
          seats: [
            Seat(channel: '7', lang: 'German'),
            Seat(channel: '8', lang: 'Korean'),
          ],
        ),
      ],
      people: [],
    );
    await cli.saveProfile(doc);
    final shown = await cli.showProfile(name);
    expect(shown.provider, 'custom');
    expect(shown.baseUrl, 'http://localhost:11434/v1');
    final listed = (await cli.listProfiles()).profiles.firstWhere(
      (entry) => entry.name == name,
    );
    expect(listed.doc!.provider, 'custom');
    await cli.deleteProfile(name);
  }, skip: skip);

  test('an own model without an address is refused in the program\'s words', () async {
    final cli = ProcessFishCli(exe!);
    final providers = await listedProviders(cli);
    if (providers == null) {
      markTestSkipped('this rusty-fish does not know `providers` yet');
      return;
    }
    const doc = ProfileDoc(
      name: 'desk-probe-no-address',
      provider: 'custom',
      model: 'local-model',
      baseUrl: null,
      host: '42',
      aiNames: [],
      limits: Limits(translationTokensPerDay: 1, questionsPerGuestPerDay: 1),
      rooms: [
        Room(
          passThrough: [],
          contextLines: 1,
          seats: [
            Seat(channel: '7', lang: 'German'),
            Seat(channel: '8', lang: 'Korean'),
          ],
        ),
      ],
      people: [],
    );
    await expectLater(cli.saveProfile(doc), throwsA(isA<CliException>()));
    final list = await cli.listProfiles();
    expect(
      list.profiles.where((entry) => entry.name == 'desk-probe-no-address'),
      isEmpty,
    );
  }, skip: skip);

  test('names, a table for someone without an id, and where the AI reads', () async {
    final cli = ProcessFishCli(exe!);
    const name = 'desk-probe-names';
    // The host is there with his name. Robin has a table and is invited, but
    // still without an ID. The AI runs on this machine.
    const doc = ProfileDoc(
      name: name,
      provider: 'custom',
      model: 'local-model',
      baseUrl: 'http://localhost:11434/v1',
      host: 'Nemo',
      aiNames: [],
      limits: Limits(translationTokensPerDay: 1, questionsPerGuestPerDay: 1),
      rooms: [
        Room(
          passThrough: [],
          contextLines: 1,
          seats: [
            Seat(channel: '7', lang: 'German', owner: 'Nemo'),
            Seat(channel: '8', lang: 'English', owner: 'Robin'),
          ],
        ),
      ],
      people: [
        Person(id: '42', name: 'Nemo'),
        Person(name: 'Robin', lang: 'Russian', invited: true),
      ],
    );
    try {
      await cli.saveProfile(doc);
    } on CliException {
      markTestSkipped('this rusty-fish does not know names yet');
      return;
    }
    addTearDown(() => cli.deleteProfile(name));

    final listed = (await cli.listProfiles()).profiles.firstWhere((entry) => entry.name == name);
    expect(listed.ok, isTrue, reason: '${listed.error}');
    final back = listed.doc!;
    expect(back.host, 'Nemo');
    expect(back.people.map((p) => p.name), ['Nemo', 'Robin']);
    expect(back.people[1].id, '', reason: 'no id yet');
    final seats = back.rooms.single.seats;
    expect(seats.map((s) => s.owner), ['Nemo', 'Robin']);
    expect(seats.map((s) => s.door), ['discord', 'discord']);
    // The table of an invited person is served, even without their ID.
    expect(seats.map((s) => s.served), [true, true]);
    expect(back.tableText(seats[1]), 'Robin · Russian');
    expect(servesText(back), 'Translates for you and Robin');

    // Where the AI reads, the program says by the address.
    expect(listed.ai!.place, 'this_machine');
    expect(listed.ai!.service, 'localhost:11434');
    expect(aiPlaceText(listed.ai!), 'Sends to this PC · localhost:11434');
  }, skip: skip);

  // Needs a program that already knows tables, mother tongues and
  // invitations. An older one refuses the new fields; that is recognised and
  // skipped, because the window has to cope with that version.
  test('tables, mother tongues and invitations go through the real program', () async {
    final cli = ProcessFishCli(exe!);
    const name = 'desk-probe-tables';
    const doc = ProfileDoc(
      name: name,
      model: 'some-model',
      baseUrl: null,
      host: '42',
      aiNames: [],
      limits: Limits(translationTokensPerDay: 5000, questionsPerGuestPerDay: 3),
      rooms: [
        Room(
          passThrough: ['English'],
          contextLines: 2,
          seats: [
            Seat(channel: '7', lang: 'German', owner: '42'),
            Seat(channel: '8', lang: 'Russian', owner: '9'),
            Seat(channel: '10', lang: 'Korean', owner: '11'),
          ],
        ),
      ],
      people: [
        Person(id: '42', gender: Gender.male, lang: 'German'),
        Person(id: '9', lang: 'Russian', neutral: ['English'], invited: true),
        Person(id: '11', lang: 'Korean'),
      ],
    );
    try {
      await cli.saveProfile(doc);
    } on CliException catch (e) {
      markTestSkipped('this rusty-fish does not know tables yet: ${e.message}');
      return;
    }
    final shown = await cli.showProfile(name);
    expect(shown.toJson(), doc.toJson());
    final listed = (await cli.listProfiles()).profiles.firstWhere(
      (entry) => entry.name == name,
    );
    final seats = listed.doc!.rooms.single.seats;
    expect(seats.map((s) => s.owner), ['42', '9', '11']);
    // The table of the host and that of the invited guest are served. At the
    // third the fish only reads along.
    expect(seats.map((s) => s.served), [true, true, false]);
    expect(servesText(listed.doc!), 'Translates for you and 1 invited guest');
    expect(readOnlyText(listed.doc!), '1 table is read only');
    await cli.deleteProfile(name);
  }, skip: skip);

  // The second door, since 22 November 2026. An older program does not know
  // it and is recognised, as with the services above.
  Future<MatrixStatus?> matrixStatus(ProcessFishCli cli) async {
    try {
      return await cli.matrixStatus();
    } on CliException {
      return null;
    }
  }

  test('the program says whether the fish is logged in to Matrix, and no secret', () async {
    final cli = ProcessFishCli(exe!);
    final status = await matrixStatus(cli);
    if (status == null) {
      markTestSkipped('this rusty-fish does not know Matrix yet');
      return;
    }
    // Whether it is logged in depends on the machine. Only the form is certain:
    // without a login the program names nobody, with one an ID.
    if (status.loggedIn) {
      expect(status.user, startsWith('@'));
    } else {
      expect(status.user, isNull);
      expect(status.homeserver, isNull);
    }
    // The same status is in the report about the secrets.
    final keys = await cli.keyStatus();
    expect(keys.stored.keys, contains(matrixEntry));
    expect(keys.matrix, status.loggedIn);
  }, skip: skip);

  test('a profile at the Matrix door goes through the real program and back', () async {
    final cli = ProcessFishCli(exe!);
    if (await matrixStatus(cli) == null) {
      markTestSkipped('this rusty-fish does not know Matrix yet');
      return;
    }
    const name = 'desk-probe-matrix';
    const doc = ProfileDoc(
      name: name,
      model: 'some-model',
      baseUrl: null,
      host: 'Nemo',
      aiNames: ['Fish'],
      limits: Limits(translationTokensPerDay: 5000, questionsPerGuestPerDay: 3),
      rooms: [
        Room(
          passThrough: ['English'],
          contextLines: 4,
          seats: [
            Seat(door: matrixDoor, channel: '!deutsch:example.org', lang: 'German', owner: 'Nemo'),
            Seat(
              door: matrixDoor,
              channel: '!russisch:example.org',
              lang: 'Russian',
              owner: 'Robin',
            ),
          ],
        ),
      ],
      people: [
        Person(name: 'Nemo', matrix: '@nemo:example.org'),
        // An ID at both doors: neither is lost on the way.
        Person(name: 'Robin', matrix: '@robin:example.org', id: '7', invited: true),
      ],
    );
    try {
      await cli.saveProfile(doc);
      final shown = await cli.showProfile(name);
      expect(shown.toJson(), doc.toJson());
      expect(shown.door, matrixDoor);
      final listed = (await cli.listProfiles()).profiles.firstWhere(
        (entry) => entry.name == name,
      );
      expect(listed.ok, isTrue);
      // Both tables are served: one's own and that of the invited person.
      expect(listed.doc!.rooms.single.seats.map((seat) => seat.served), [true, true]);

      // A table at the other door: since 23 November 2026 a mixed room. The
      // program accepts it and returns it unchanged; until then it refused it.
      const mixed = ProfileDoc(
        name: name,
        model: 'some-model',
        baseUrl: null,
        host: '@nemo:example.org',
        aiNames: [],
        limits: Limits(translationTokensPerDay: 5000, questionsPerGuestPerDay: 3),
        rooms: [
          Room(
            passThrough: [],
            contextLines: 4,
            seats: [
              Seat(door: matrixDoor, channel: '!deutsch:example.org', lang: 'German'),
              Seat(channel: '8', lang: 'Russian'),
            ],
          ),
        ],
        people: [],
      );
      await cli.saveProfile(mixed);
      final crossed = await cli.showProfile(name);
      expect(crossed.toJson(), mixed.toJson());
      expect(crossed.doors, {matrixDoor, discordDoor});
      expect(crossed.rooms.single.seats.map((seat) => seat.door), [matrixDoor, discordDoor]);
      // And saved a second time it stays as it is.
      await cli.saveProfile(crossed);
      expect((await cli.showProfile(name)).toJson(), mixed.toJson());
      // A table at two doors at once is not possible; an ID that is nothing at
      // the door of the table is still refused by the program.
      const wrong = ProfileDoc(
        name: name,
        model: 'some-model',
        baseUrl: null,
        host: '@nemo:example.org',
        aiNames: [],
        limits: Limits(translationTokensPerDay: 5000, questionsPerGuestPerDay: 3),
        rooms: [
          Room(
            passThrough: [],
            contextLines: 4,
            seats: [
              Seat(door: matrixDoor, channel: '!deutsch:example.org', lang: 'German'),
              Seat(channel: '!russisch:example.org', lang: 'Russian'),
            ],
          ),
        ],
        people: [],
      );
      await expectLater(
        cli.saveProfile(wrong),
        throwsA(
          isA<CliException>().having((e) => e.message, 'message', contains('Discord id')),
        ),
      );
      // The refused profile has not replaced the saved one.
      expect((await cli.showProfile(name)).toJson(), mixed.toJson());
    } finally {
      await cli.deleteProfile(name);
    }
  }, skip: skip);

  test('a fish with no profile to serve says why and ends', () async {
    final cli = ProcessFishCli(exe!);
    // Only in an empty folder: with a valid profile the fish would log in to
    // Discord with the real bot. A test must never do that.
    if ((await cli.listProfiles()).profiles.isNotEmpty) {
      markTestSkipped('the throwaway folder is not empty; not starting a real fish');
      return;
    }
    final run = await cli.runAll();
    final lines = <String>[];
    final listening = run.lines.listen(lines.add);
    final code = await run.exitCode.timeout(const Duration(seconds: 20));
    await Future<void>.delayed(const Duration(milliseconds: 200));
    await listening.cancel();
    expect(code, isNot(0));
    expect(lines, isNotEmpty);
  }, skip: skip);
}
