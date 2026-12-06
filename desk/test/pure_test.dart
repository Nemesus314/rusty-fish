// Tests of the parts that get by without a window.

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' show Brightness, ThemeMode;
import 'package:rusty_fish_desk/about.dart';
import 'package:rusty_fish_desk/cli.dart';
import 'package:rusty_fish_desk/desk_state.dart';
import 'package:rusty_fish_desk/log_file.dart';
import 'package:rusty_fish_desk/model.dart';
import 'package:rusty_fish_desk/overview.dart';
import 'package:rusty_fish_desk/share.dart';
import 'package:rusty_fish_desk/theme_choice.dart';

void main() {
  group('locating the program', () {
    const own = r'D:\repo\desk\build\windows\x64\runner\Debug\rusty_fish_desk.exe';

    test('the environment variable wins when the file exists', () {
      final found = locateFish(
        environment: {'RUSTY_FISH_EXE': r'E:\tools\rusty-fish.exe'},
        ownExecutable: own,
        exists: (path) => path == r'E:\tools\rusty-fish.exe',
      );
      expect(found.found, r'E:\tools\rusty-fish.exe');
    });

    test('next to the own exe comes before the build folder', () {
      const beside = r'D:\repo\desk\build\windows\x64\runner\Debug\rusty-fish.exe';
      final found = locateFish(
        environment: const {},
        ownExecutable: own,
        exists: (path) => path == beside || path == r'D:\repo\target\debug\rusty-fish.exe',
      );
      expect(found.found, beside);
    });

    test('the search walks up to the build folder of the repository', () {
      final found = locateFish(
        environment: const {},
        ownExecutable: own,
        exists: (path) => path == r'D:\repo\target\debug\rusty-fish.exe',
      );
      expect(found.found, r'D:\repo\target\debug\rusty-fish.exe');
    });

    test('when nothing is found, every checked place is listed', () {
      final found = locateFish(
        environment: {'RUSTY_FISH_EXE': r'E:\gone\rusty-fish.exe'},
        ownExecutable: r'D:\a\b\desk.exe',
        exists: (_) => false,
      );
      expect(found.found, isNull);
      expect(found.checked, [
        r'E:\gone\rusty-fish.exe',
        r'D:\a\b\rusty-fish.exe',
        r'D:\a\b\target\debug\rusty-fish.exe',
        r'D:\a\target\debug\rusty-fish.exe',
        r'D:\target\debug\rusty-fish.exe',
      ]);
    });

    test('on other systems the file has no .exe ending', () {
      final found = locateFish(
        environment: const {},
        ownExecutable: '/opt/fish/desk',
        exists: (path) => path == '/opt/fish/rusty-fish',
        windows: false,
      );
      expect(found.found, '/opt/fish/rusty-fish');
    });
  });

  test('a log line is stamped with date and time, padded', () {
    expect(logStamp(DateTime(2026, 11, 21, 3, 2, 52)), '2026-11-21 03:02:52');
    expect(logStamp(DateTime(2027, 1, 5, 23, 59, 9)), '2027-01-05 23:59:09');
  });

  group('the log file', () {
    late Directory home;

    setUp(() {
      home = Directory.systemTemp.createTempSync('rf-log-');
      Directory('${home.path}${Platform.pathSeparator}profiles').createSync();
    });

    tearDown(() => home.deleteSync(recursive: true));

    String profiles() => '${home.path}${Platform.pathSeparator}profiles';

    test('lies beside the profiles and keeps what earlier runs wrote', () {
      final first = openLogFile(profiles(), 'study');
      first.write('one');
      final second = openLogFile(profiles(), 'study');
      second.write('two');

      final sep = Platform.pathSeparator;
      expect(second.path, '${home.path}${sep}logs${sep}study.log');
      expect(File(second.path).readAsStringSync(), 'one\ntwo\n');
      // In the folder of the profiles itself there is nothing new.
      expect(Directory(profiles()).listSync(), isEmpty);
    });

    test('a file that grew too large is set aside, and only one old one stays', () {
      final sep = Platform.pathSeparator;
      final old = File('${home.path}${sep}logs${sep}study.old.log');

      openLogFile(profiles(), 'study', maxBytes: 5).write('first run');
      openLogFile(profiles(), 'study', maxBytes: 5).write('second run');
      expect(old.readAsStringSync(), 'first run\n');

      final third = openLogFile(profiles(), 'study', maxBytes: 5);
      third.write('third run');
      expect(old.readAsStringSync(), 'second run\n');
      expect(File(third.path).readAsStringSync(), 'third run\n');
    });

    // The rights of a folder: the nine switches for account, group, others.
    int rights(String path) => FileStat.statSync(path).mode & 0x1FF;

    test('its folder is for this account only, like the folders of the fish', () {
      final sep = Platform.pathSeparator;
      openLogFile(profiles(), 'study').write('one');
      expect(rights('${home.path}${sep}logs'), 0x1C0, reason: '0700');
    }, skip: Platform.isWindows ? 'the rights of a folder are a matter of Unix' : null);

    test('a folder that is already there stays as it is', () {
      final sep = Platform.pathSeparator;
      final logs = Directory('${home.path}${sep}logs')..createSync();
      Process.runSync('chmod', ['755', logs.path]);
      openLogFile(profiles(), 'study').write('one');
      expect(rights(logs.path), 0x1ED, reason: '0755');
    }, skip: Platform.isWindows ? 'the rights of a folder are a matter of Unix' : null);
  });

  test('the hint about a PC that sleeps says what the fish does on this system', () {
    final windows = awakeHint(keepsAwake: true);
    final elsewhere = awakeHint(keepsAwake: false);
    expect(windows, contains('it keeps Windows from going to sleep by itself'));
    expect(elsewhere, isNot(contains('Windows')));
    expect(elsewhere, contains('does not keep the PC awake'));
    // What holds everywhere is in both.
    for (final hint in [windows, elsewhere]) {
      expect(hint, contains('as long as this PC stays on and awake'));
      expect(hint, contains('Closing a laptop lid still stops it.'));
    }
  });

  test('numbers are grouped the English way', () {
    expect(groupThousands(0), '0');
    expect(groupThousands(999), '999');
    expect(groupThousands(3231), '3,231');
    expect(groupThousands(100000), '100,000');
    expect(groupThousands(1234567), '1,234,567');
  });

  test('profile names follow the rule of the program', () {
    for (final good in ['tea', 'tea-time', 'a_b', '0', 'x' * 40]) {
      expect(profileNamePattern.hasMatch(good), isTrue, reason: good);
    }
    for (final bad in ['', 'Tea', 'tea time', 'tee.toml', 'чай', 'x' * 41]) {
      expect(profileNamePattern.hasMatch(bad), isFalse, reason: bad);
    }
  });

  test('a listed profile is read in the form the program sends', () {
    final list = ProfileList.fromJson(
      jsonDecode('''
      {"dir": "C:\\\\fish", "profiles": [
        {"name": "tea", "path": "C:\\\\fish\\\\tea.toml", "ok": true, "error": null,
         "model": "m", "base_url": null, "host": "100", "ai_names": ["Fish", "Фиш"],
         "limits": {"translation_tokens_per_day": 100000, "questions_per_guest_per_day": 10},
         "rooms": [{"pass_through": ["English"], "context_lines": 10,
                    "seats": [{"channel": "111", "lang": "German", "gender": "male"},
                              {"channel": "222", "lang": "Russian", "gender": null}]}],
         "people": [{"id": "200", "gender": "female"}],
         "usage": {"day": "2026-11-20", "translation_tokens": 3231, "allowed_today": 102500},
         "running": true},
        {"name": "old", "path": "C:\\\\fish\\\\old.toml", "ok": false,
         "error": "configuration: no `[[room]]` is defined", "usage": null, "running": false}
      ]}''')
          as Map<String, dynamic>,
    );
    expect(list.dir, r'C:\fish');
    final tea = list.profiles[0];
    expect(tea.ok, isTrue);
    expect(tea.running, isTrue);
    expect(tea.doc!.aiNames, ['Fish', 'Фиш']);
    expect(tea.doc!.rooms.single.seats[0].gender, Gender.male);
    expect(tea.doc!.rooms.single.seats[1].gender, isNull);
    expect(tea.doc!.people.single.gender, Gender.female);
    expect(tea.usage!.allowedToday, 102500);

    final old = list.profiles[1];
    expect(old.ok, isFalse);
    expect(old.doc, isNull);
    expect(old.error, contains('no `[[room]]`'));
  });

  test('a profile goes out in the form the program reads', () {
    const doc = ProfileDoc(
      name: 'tea',
      model: 'm',
      baseUrl: null,
      host: '100',
      aiNames: ['Fish'],
      limits: Limits(translationTokensPerDay: 5, questionsPerGuestPerDay: 2),
      rooms: [
        Room(
          passThrough: ['English'],
          contextLines: 3,
          seats: [
            Seat(channel: '111', lang: 'German', gender: Gender.male),
            Seat(channel: '222', lang: 'Russian'),
          ],
        ),
      ],
      people: [Person(id: '200', gender: Gender.female)],
    );
    final json = doc.toJson();
    expect(json.keys, [
      'name',
      'provider',
      'model',
      'base_url',
      'host',
      'ai_names',
      'limits',
      'rooms',
      'people',
    ]);
    expect(json['base_url'], isNull);
    // If the profile does not say, the service that existed before the choice
    // applies.
    expect(json['provider'], 'openai');
    expect((json['rooms'] as List).single['seats'][1]['gender'], isNull);
    // There and back it stays the same profile.
    final again = ProfileDoc.fromJson(
      jsonDecode(jsonEncode(json)) as Map<String, dynamic>,
    );
    expect(again.toJson(), json);
  });

  group('AI services', () {
    test('the list of services is read in the form the program sends', () {
      final list = [
        for (final item
            in jsonDecode('''
          [{"id": "openai", "label": "ChatGPT (OpenAI)",
            "base_url": "https://api.openai.com/v1", "needs_key": true},
           {"id": "custom", "label": "Own model or other service",
            "base_url": null, "needs_key": false},
           {"id": "bare"}]''')
                as List)
          Provider.fromJson(item as Map<String, dynamic>),
      ];
      expect(list[0].id, 'openai');
      expect(list[0].label, 'ChatGPT (OpenAI)');
      expect(list[0].baseUrl, 'https://api.openai.com/v1');
      expect(list[0].needsKey, isTrue);
      expect(list[0].needsAddress, isFalse);

      expect(list[1].baseUrl, isNull);
      expect(list[1].needsKey, isFalse);
      expect(list[1].needsAddress, isTrue);

      // If something is not given, the entry stays readable: the ID serves as
      // the name, and in case of doubt a key is asked for.
      expect(list[2].label, 'bare');
      expect(list[2].needsKey, isTrue);
    });

    test('a profile names its service, and none means the first there was', () {
      Map<String, dynamic> profile(String? provider) => {
        'name': 'p',
        'provider': ?provider,
        'model': 'm',
        'host': '1',
        'rooms': <Object>[],
      };
      expect(ProfileDoc.fromJson(profile('xai')).provider, 'xai');
      // An older program does not name the service.
      expect(ProfileDoc.fromJson(profile(null)).provider, 'openai');
      expect(ProfileDoc.fromJson(profile(' ')).provider, 'openai');
      expect(ProfileDoc.blank().provider, 'openai');
      expect(
        const ProfileDoc(
          name: 'a',
          provider: 'google',
          model: 'm',
          baseUrl: null,
          host: '1',
          aiNames: [],
          limits: Limits(translationTokensPerDay: 1, questionsPerGuestPerDay: 1),
          rooms: [],
          people: [],
        ).renamed('b').provider,
        'google',
      );
    });

    test('the key status holds one yes or no per entry of the store', () {
      final status = KeyStatus.fromJson(
        jsonDecode(
              '{"discord": true, "openai": true, "xai": false, "google": false, '
              '"anthropic": true, "custom": false}',
            )
            as Map<String, dynamic>,
      );
      expect(status.discord, isTrue);
      expect(status.has('openai'), isTrue);
      expect(status.has('xai'), isFalse);
      expect(status.has('anthropic'), isTrue);
      // What the program does not name counts as not stored.
      expect(status.has('never-heard-of'), isFalse);
      // An older program names only two entries.
      final old = KeyStatus.fromJson(const {'openai': true, 'discord': false});
      expect(old.has('openai'), isTrue);
      expect(old.has('xai'), isFalse);
    });
  });

  // Nemesus on 20 November 2026 (translated from German): "to set the mother
  // tongue and the neutral language per Discord number", and: "There should
  // also be the function 'Invite'. And then a tick for who is invited."
  group('language at the person, tables and invitations', () {
    Map<String, dynamic> listed(String people, String seats) =>
        jsonDecode('''
        {"dir": "C:\\\\fish", "profiles": [
          {"name": "tea", "path": "C:\\\\fish\\\\tea.toml", "ok": true, "error": null,
           "provider": "openai", "model": "m", "base_url": null, "host": "100",
           "ai_names": [],
           "limits": {"translation_tokens_per_day": 1, "questions_per_guest_per_day": 1},
           "rooms": [{"pass_through": ["English"], "context_lines": 10, "seats": $seats}],
           "people": $people, "usage": null, "running": false}
        ]}''')
            as Map<String, dynamic>;

    test('the new fields are read and go back out unchanged', () {
      final doc = ProfileList.fromJson(
        listed(
          '[{"id": "100", "gender": "male", "lang": "German", "neutral": null, "invited": false},'
              ' {"id": "200", "gender": null, "lang": "Russian", "neutral": ["English", "French"], "invited": true},'
              ' {"id": "300", "gender": "female", "lang": null, "neutral": [], "invited": false}]',
          '[{"channel": "111", "lang": "German", "gender": null, "owner": "100", "served": true},'
              ' {"channel": "222", "lang": "Russian", "gender": null, "owner": "200", "served": true},'
              ' {"channel": "333", "lang": "Korean", "gender": null, "owner": "300", "served": false}]',
        ),
      ).profiles.single.doc!;

      final guest = doc.people[1];
      expect(guest.gender, isNull, reason: 'a form is optional now');
      expect(guest.lang, 'Russian');
      expect(guest.neutral, ['English', 'French']);
      expect(guest.invited, isTrue);
      expect(doc.people[0].neutral, isNull);
      // An empty list is a different statement from none: for this person
      // nothing stays untranslated.
      expect(doc.people[2].neutral, isEmpty);
      expect(doc.rooms.single.seats.map((s) => s.owner), ['100', '200', '300']);
      expect(doc.rooms.single.seats.map((s) => s.served), [true, true, false]);

      final json = doc.toJson();
      final people = json['people'] as List;
      expect(people[1], {
        'discord': '200',
        'gender': null,
        'lang': 'Russian',
        'neutral': ['English', 'French'],
        'invited': true,
      });
      expect((people[2] as Map)['neutral'], isEmpty);
      final seats = (json['rooms'] as List).single['seats'] as List;
      expect((seats[1] as Map)['owner'], '200');
      // Whether a table is served is decided by the program. The window does not
      // send it back.
      expect((seats[1] as Map).containsKey('served'), isFalse);
      // There and back it stays the same profile.
      final again = ProfileDoc.fromJson(jsonDecode(jsonEncode(json)) as Map<String, dynamic>);
      expect(again.toJson(), json);
    });

    test('a document without the new fields reads as before', () {
      final doc = ProfileList.fromJson(
        listed(
          '[{"id": "200", "gender": "female"}]',
          '[{"channel": "111", "lang": "German", "gender": "male"},'
              ' {"channel": "222", "lang": "Russian", "gender": null}]',
        ),
      ).profiles.single.doc!;

      final person = doc.people.single;
      expect(person.gender, Gender.female);
      expect(person.lang, isNull);
      expect(person.neutral, isNull);
      expect(person.invited, isFalse);
      for (final seat in doc.rooms.single.seats) {
        expect(seat.owner, isNull);
        expect(seat.served, isTrue, reason: 'an older program serves every table');
      }
      // What is not set does not go out either. An older program refuses fields
      // it does not know.
      final json = doc.toJson();
      expect((json['people'] as List).single, {'discord': '200', 'gender': 'female'});
      expect(((json['rooms'] as List).single['seats'] as List).first, {
        'channel': '111',
        'lang': 'German',
        'gender': 'male',
      });
    });

    ProfileDoc tables(List<Person> people, List<Seat> seats) => ProfileDoc(
      name: 'p',
      model: 'm',
      baseUrl: null,
      host: '100',
      aiNames: const [],
      limits: const Limits(translationTokensPerDay: 1, questionsPerGuestPerDay: 1),
      rooms: [Room(passThrough: const [], contextLines: 1, seats: seats)],
      people: people,
    );

    test('the language of a table is the mother tongue of its owner', () {
      final doc = tables(
        const [Person(id: '200', lang: 'Russian'), Person(id: '300')],
        const [
          Seat(channel: '1', lang: 'German'),
          Seat(channel: '2', lang: 'Polish', owner: '200'),
          Seat(channel: '3', lang: 'Korean', owner: '300'),
          Seat(channel: '4', lang: 'Greek', owner: '999'),
        ],
      );
      final seats = doc.rooms.single.seats;
      expect(doc.languageAt(seats[0]), 'German');
      expect(doc.languageAt(seats[1]), 'Russian');
      // No entry for the mother tongue: then the language of the seat applies.
      expect(doc.languageAt(seats[2]), 'Korean');
      expect(doc.languageAt(seats[3]), 'Greek');
    });

    test('the card line says whom this fish translates for', () {
      // A profile from the time before the tables: nobody owns a seat.
      final old = tables(const [], const [
        Seat(channel: '1', lang: 'German'),
        Seat(channel: '2', lang: 'Russian'),
      ]);
      expect(servesText(old), 'Translates at every table');
      expect(readOnlyText(old), isNull);

      final hostAndGuest = tables(const [], const [
        Seat(channel: '1', lang: 'German', owner: '100'),
        Seat(channel: '2', lang: 'Russian', owner: '200'),
      ]);
      expect(servesText(hostAndGuest), 'Translates for you and 1 invited guest');
      expect(readOnlyText(hostAndGuest), isNull);

      final oneReadOnly = tables(const [], const [
        Seat(channel: '1', lang: 'German', owner: '100'),
        Seat(channel: '2', lang: 'Russian', owner: '200', served: false),
      ]);
      expect(servesText(oneReadOnly), 'Translates for you');
      expect(readOnlyText(oneReadOnly), '1 table is read only');

      final many = tables(const [], const [
        Seat(channel: '1', lang: 'German', owner: '100'),
        Seat(channel: '2', lang: 'Russian', owner: '200'),
        Seat(channel: '3', lang: 'Korean', owner: '300'),
        Seat(channel: '4', lang: 'Greek', owner: '400', served: false),
        Seat(channel: '5', lang: 'Polish', owner: '500', served: false),
        Seat(channel: '6', lang: 'French'),
      ]);
      expect(
        servesText(many),
        'Translates for you and 2 invited guests, and at 1 table without an owner',
      );
      expect(readOnlyText(many), '2 tables are read only');

      final guestsOnly = tables(const [], const [
        Seat(channel: '1', lang: 'German', owner: '200'),
        Seat(channel: '2', lang: 'Russian', owner: '300', served: false),
      ]);
      expect(servesText(guestsOnly), 'Translates for 1 invited guest');

      final nobody = tables(const [], const [
        Seat(channel: '1', lang: 'German', owner: '200', served: false),
        Seat(channel: '2', lang: 'Russian', owner: '300', served: false),
      ]);
      expect(servesText(nobody), 'Translates at no table');
      expect(readOnlyText(nobody), '2 tables are read only');
    });
  });

  group('names the host gives, and the door of a table', () {
    // The host is called Nemo and has an ID, Robin has none yet, and a third
    // person is there with only their ID.
    ProfileDoc named({String host = 'Nemo', String hostTable = 'Nemo'}) => ProfileDoc(
      name: 'tea',
      provider: 'openai',
      model: 'm',
      baseUrl: null,
      host: host,
      aiNames: const [],
      limits: const Limits(translationTokensPerDay: 1, questionsPerGuestPerDay: 1),
      rooms: [
        Room(
          passThrough: const [],
          contextLines: 1,
          seats: [
            Seat(channel: '1', lang: 'German', owner: hostTable),
            const Seat(channel: '2', lang: 'English', owner: 'Robin'),
            const Seat(channel: '3', lang: 'Korean', owner: '300'),
          ],
        ),
      ],
      people: const [
        Person(id: '100', name: 'Nemo'),
        Person(name: 'Robin', lang: 'Russian', invited: true),
        Person(id: '300'),
      ],
    );

    test('a person is read with a name and an id, under the new and the old word', () {
      final robin = Person.fromJson({'name': 'Robin', 'discord': '7'});
      expect(robin.name, 'Robin');
      expect(robin.id, '7');
      expect(robin.ref, 'Robin', reason: 'tables point at a person by name');

      // This is how the program wrote it until 21 November 2026.
      final old = Person.fromJson({'id': '7', 'name': null});
      expect(old.name, isNull);
      expect(old.id, '7');
      expect(old.ref, '7');
    });

    test('a name goes out, an id that is not known yet does not', () {
      expect(const Person(name: 'Robin').toJson(), {'name': 'Robin', 'gender': null});
      expect(const Person(id: '7', name: 'Robin').toJson(), {
        'name': 'Robin',
        'discord': '7',
        'gender': null,
      });
    });

    test('the card says for whom a table is built', () {
      final doc = named();
      final seats = doc.rooms.single.seats;
      expect(doc.tableText(seats[0]), 'Nemo · German');
      // The mother tongue of the owner applies, even without an ID.
      expect(doc.tableText(seats[1]), 'Robin · Russian');
      // Whoever has no name does not appear as a number.
      expect(doc.tableText(seats[2]), 'Korean');
    });

    test('a named guest is named, the others are counted', () {
      expect(servesText(named()), 'Translates for you, Robin and 1 invited guest');
    });

    test('the host is the same person by name and by id', () {
      // The profile names the host by the ID, his table by the name.
      expect(servesText(named(host: '100')), startsWith('Translates for you,'));
      // And the other way round.
      expect(servesText(named(hostTable: '100')), startsWith('Translates for you,'));
      final doc = named();
      expect(doc.isHost(doc.people[0]), isTrue);
      expect(doc.isHost(doc.people[1]), isFalse);
    });

    test('a table names its door, and Discord is meant when none is named', () {
      expect(Seat.fromJson({'channel': '1', 'lang': 'German'}).door, 'discord');
      expect(Seat.fromJson({'door': 'matrix', 'channel': '1', 'lang': 'German'}).door, 'matrix');
      expect(const Seat(channel: '1', lang: 'German').toJson().containsKey('door'), isFalse);
      expect(const Seat(door: 'matrix', channel: '1', lang: 'German').toJson()['door'], 'matrix');
    });

    test('the connection says which doors, and whether the way is encrypted', () {
      Room over(List<String> doors) => Room(
        passThrough: const [],
        contextLines: 1,
        seats: [for (final door in doors) Seat(door: door, channel: '1', lang: 'German')],
      );
      expect(
        connectionText(over(['discord', 'discord'])),
        'Discord ⇄ Discord · not end-to-end encrypted',
      );
      // A room is as open as its most open table.
      expect(
        connectionText(over(['discord', 'matrix'])),
        'Discord ⇄ Matrix · not end-to-end encrypted on Discord',
      );
      // Even then the fish reads along, and with it the AI service.
      expect(
        connectionText(over(['matrix', 'matrix'])),
        'Matrix ⇄ Matrix · end-to-end encrypted up to the fish',
      );
      expect(connectionHint, contains('AI service reads every message'));
    });
  });

  group('rooms shared as text', () {
    // Nemo is the host and has invited Robin.
    ProfileDoc hosted() => const ProfileDoc(
      name: 'tea',
      provider: 'anthropic',
      model: 'some-secret-choice',
      baseUrl: null,
      host: 'Nemo',
      aiNames: ['Fish'],
      limits: Limits(translationTokensPerDay: 777, questionsPerGuestPerDay: 3),
      rooms: [
        Room(
          passThrough: ['English'],
          contextLines: 4,
          seats: [
            Seat(channel: '111', lang: 'German', owner: 'Nemo', served: true),
            Seat(channel: '222', lang: 'English', owner: 'Robin', gender: Gender.female),
          ],
        ),
      ],
      people: [
        Person(id: '100', name: 'Nemo', lang: 'German', gender: Gender.male),
        Person(id: '200', name: 'Robin', lang: 'Russian', neutral: ['English'], invited: true),
      ],
    );

    test('what both fish must agree on goes out and comes back the same', () {
      final shared = readSharedRooms(shareRoomsText(hosted()))!;
      final seats = shared.rooms.single.seats;
      expect(seats.map((s) => s.channel), ['111', '222']);
      expect(seats.map((s) => s.lang), ['German', 'English']);
      expect(seats.map((s) => s.owner), ['Nemo', 'Robin']);
      expect(seats.map((s) => s.door), ['discord', 'discord']);
      expect(seats[1].gender, Gender.female);
      expect(shared.rooms.single.passThrough, ['English']);
      expect(shared.people.map((p) => p.name), ['Nemo', 'Robin']);
      expect(shared.people.map((p) => p.id), ['100', '200']);
      expect(shared.people[1].lang, 'Russian');
      expect(shared.people[1].neutral, ['English']);
    });

    test('whoever pastes can be a named person or the bare ID a table belongs to', () {
      // Only people with an ID: the choice is as it was.
      expect(hostCandidates(readSharedRooms(shareRoomsText(hosted()))!), ['Nemo', 'Robin']);

      // Measured on 25 November 2026: a host who is in the profile with only his
      // ID, and to whom both tables belong, was not offered as a choice.
      const shared = SharedRooms(
        rooms: [
          Room(
            passThrough: [],
            contextLines: 10,
            seats: [
              Seat(
                door: matrixDoor,
                channel: '!a:example.org',
                lang: 'English',
                owner: '@host:example.org',
              ),
              Seat(
                door: matrixDoor,
                channel: '!b:example.org',
                lang: 'German',
                owner: '@host:example.org',
              ),
              Seat(channel: '333', lang: 'Russian', owner: 'Robin'),
              Seat(channel: '444', lang: 'French', owner: 'Kim'),
              Seat(channel: '555', lang: 'Korean'),
            ],
          ),
        ],
        people: [
          Person(id: '200', name: 'Robin'),
          // Still without an ID: the fish could recognise this host by nothing.
          Person(name: 'Kim'),
        ],
      );
      // Every ID once, the people first; a table without an owner does not count.
      expect(hostCandidates(shared), ['Robin', '@host:example.org']);
    });

    test('what belongs to each fish alone stays at home', () {
      final text = shareRoomsText(hosted());
      // Who is invited, who the host is, which AI, which limits.
      for (final private in [
        'invited',
        'host',
        'anthropic',
        'some-secret-choice',
        'Fish',
        '777',
        'context_lines',
        'served',
      ]) {
        expect(text, isNot(contains(private)), reason: private);
      }
      final shared = readSharedRooms(text)!;
      expect(shared.people.every((p) => !p.invited), isTrue);
      // How much context the AI sees costs money and belongs to each fish itself.
      expect(shared.rooms.single.contextLines, 10);
    });

    test('an invitation in a text someone else wrote is not taken over', () {
      final forged = shareRoomsText(hosted()).replaceFirst(
        '"name": "Robin",',
        '"name": "Robin", "invited": true,',
      );
      expect(forged, contains('"invited": true'));
      expect(readSharedRooms(forged)!.people.every((p) => !p.invited), isTrue);
    });

    test('the text is still read with a greeting around it or inside a code block', () {
      final text = shareRoomsText(hosted());
      expect(readSharedRooms('Here you go:\n```\n$text\n```\nSee you!'), isNotNull);
      expect(readSharedRooms('   \n$text\n\n'), isNotNull);
    });

    test('what is no room text is refused instead of half read', () {
      expect(readSharedRooms(''), isNull);
      expect(readSharedRooms('hello'), isNull);
      expect(readSharedRooms('{}'), isNull);
      expect(readSharedRooms('{"rusty_fish_rooms": 1, "rooms": []}'), isNull);
      expect(readSharedRooms('{"rusty_fish_rooms": 2, "rooms": [{"seats": []}]}'), isNull);
      // A room with a single table is not a conversation.
      expect(
        readSharedRooms(
          '{"rusty_fish_rooms": 1, "rooms": [{"seats": [{"channel": "1", "lang": "German"}]}]}',
        ),
        isNull,
      );
      // A program has prettified the quotation marks.
      expect(readSharedRooms(shareRoomsText(hosted()).replaceAll('"', '“')), isNull);
    });
  });

  group('the About window', () {
    test('it shows the version the window really has', () {
      // The number is in two places. This test keeps them the same.
      final pubspec = File('pubspec.yaml').readAsStringSync();
      expect(pubspec, contains('\nversion: $deskVersion+'));
    });
  });

  group('lines of a fish that serves several profiles', () {
    test('a line says which profile it is about', () {
      expect(profileOfLine('rusty-fish: [probe] consent stored'), ('probe', 'consent stored'));
      expect(
        profileOfLine('rusty-fish: [tea-time] cannot start: OpenAI API key not stored'),
        ('tea-time', 'cannot start: OpenAI API key not stored'),
      );
    });

    test('a line about the whole fish names no profile', () {
      expect(profileOfLine('rusty-fish: connected to Discord as Rusty Fish'), isNull);
      expect(profileOfLine('rusty-fish: stopping'), isNull);
      // Square brackets in the middle of the text are not a profile.
      expect(profileOfLine('rusty-fish: click received on [x] y'), isNull);
      expect(profileOfLine('something else: [probe] x'), isNull);
    });
  });

  group('where the AI reads', () {
    test('the card says it in words, by what the program found', () {
      expect(
        aiPlaceText(const AiReach(service: 'api.openai.com', place: 'outside')),
        'Sends to an outside service · api.openai.com',
      );
      expect(
        aiPlaceText(const AiReach(service: 'localhost:11434', place: 'this_machine')),
        'Sends to this PC · localhost:11434',
      );
      expect(
        aiPlaceText(const AiReach(service: '192.168.1.20:8000', place: 'own_network')),
        'Sends to your own network · 192.168.1.20:8000',
      );
      // A place this window does not know: rather nothing than something guessed.
      expect(aiPlaceText(const AiReach(service: 'x', place: 'on the moon')), isNull);
      // The line promises no more than the fish can check.
      expect(aiPlaceHint, contains('open source'));
      expect(aiPlaceHint, contains('cannot check'));
    });

    test('it is read from the list, and an older program simply does not say', () {
      Map<String, dynamic> entry(String extra) =>
          jsonDecode('''{"name": "tea", "path": "p", "ok": true, "model": "m", "host": "100",
            "rooms": [], "people": [], "usage": null, "running": false$extra}''')
              as Map<String, dynamic>;
      final told = ProfileEntry.fromJson(
        entry(', "ai": {"service": "localhost:11434", "place": "this_machine"}'),
      );
      expect(told.ai!.service, 'localhost:11434');
      expect(told.ai!.place, 'this_machine');
      expect(ProfileEntry.fromJson(entry('')).ai, isNull);
    });
  });

  group('light or dark', () {
    test('the choice is written as a word and read back', () {
      for (final mode in ThemeMode.values) {
        expect(themeModeFromText(themeModeToText(mode)), mode);
      }
      expect(themeModeFromText(null), ThemeMode.system);
      expect(themeModeFromText('purple'), ThemeMode.system);
    });

    test('it is kept in the folder of rusty-fish, by the rule of the program', () {
      expect(
        deskSettingsPath(environment: {'APPDATA': r'C:\Users\x\AppData\Roaming'}, windows: true),
        r'C:\Users\x\AppData\Roaming\rusty-fish\desk.json',
      );
      expect(
        deskSettingsPath(
          environment: {'RUSTY_FISH_HOME': r'D:\fish', 'APPDATA': r'C:\x'},
          windows: true,
        ),
        r'D:\fish\desk.json',
      );
      expect(deskSettingsPath(environment: {'RUSTY_FISH_HOME': '/fish'}, windows: false), '/fish/desk.json');
      // Under Linux like the program: first XDG_CONFIG_HOME, otherwise ~/.config.
      expect(
        deskSettingsPath(environment: {'HOME': '/home/x'}, windows: false),
        '/home/x/.config/rusty-fish/desk.json',
      );
      expect(
        deskSettingsPath(
          environment: {'XDG_CONFIG_HOME': '/cfg', 'HOME': '/home/x'},
          windows: false,
        ),
        '/cfg/rusty-fish/desk.json',
      );
      // Set to empty counts as not set.
      expect(
        deskSettingsPath(
          environment: {'RUSTY_FISH_HOME': ' ', 'XDG_CONFIG_HOME': '', 'HOME': '/home/x'},
          windows: false,
        ),
        '/home/x/.config/rusty-fish/desk.json',
      );
      expect(
        deskSettingsPath(environment: {'HOME': '/Users/x'}, windows: false, macOS: true),
        '/Users/x/Library/Application Support/rusty-fish/desk.json',
      );
      // Without a place the choice holds only as long as the window is open.
      expect(deskSettingsPath(environment: {}, windows: false), isNull);
      expect(deskSettingsPath(environment: {'HOME': '/home/x'}, windows: true), isNull);
    });

    test('the first click turns what is shown around, and the choice is remembered', () {
      final remembered = <ThemeMode>[];
      final choice = ThemeChoice(remember: remembered.add);
      expect(choice.value, ThemeMode.system);
      // Windows is set to light: the first click makes it dark.
      choice.toggle(Brightness.light);
      expect(choice.value, ThemeMode.dark);
      choice.toggle(Brightness.dark);
      expect(choice.value, ThemeMode.light);
      expect(remembered, [ThemeMode.dark, ThemeMode.light]);
    });

    test('the choice survives closing the window, and a broken file does no harm', () {
      final dir = Directory.systemTemp.createTempSync('rusty-fish-theme');
      addTearDown(() => dir.deleteSync(recursive: true));
      // The folder may still be missing.
      final path = '${dir.path}${Platform.pathSeparator}new${Platform.pathSeparator}desk.json';
      expect(readThemeMode(path), ThemeMode.system, reason: 'no file yet');
      writeThemeMode(path, ThemeMode.dark);
      expect(readThemeMode(path), ThemeMode.dark);
      File(path).writeAsStringSync('not json');
      expect(readThemeMode(path), ThemeMode.system);
    });
  });
}
