// Tests of the window for the second door, Matrix, against the fake: the
// fish's account in the Secrets window, the door of a profile and the
// indicator in the title bar. No program, no Matrix, no account.

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:rusty_fish_desk/main.dart';
import 'package:rusty_fish_desk/model.dart';
import 'package:rusty_fish_desk/share.dart';

import 'fake_cli.dart';

const today = '2026-11-22';

/// Wider than in the other tests (1400 there). The font of the tests is much
/// wider than the real one, and with the indicator for Matrix there are three
/// indicators in the title bar. Measured on 22 November 2026 with the real
/// font of Windows: the title bar then needs about 1080 points in its
/// longest form, and the window opens with 1280.
Future<void> open(WidgetTester tester, FakeCli fake, {double width = 1700}) async {
  tester.view.physicalSize = Size(width, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(DeskApp(cli: fake, refreshEvery: null, today: () => today));
  await tester.pumpAndSettle();
}

Finder inCard(String profile, Finder what) =>
    find.descendant(of: find.byKey(ValueKey('profile-$profile')), matching: what);

String textOf(WidgetTester tester, Key key) {
  final field = find.descendant(of: find.byKey(key), matching: find.byType(EditableText));
  return tester.widget<EditableText>(field).controller.text;
}

Future<void> choose(WidgetTester tester, String key, String option) async {
  await tester.ensureVisible(find.byKey(ValueKey(key)));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(ValueKey(key)));
  await tester.pumpAndSettle();
  await tester.tap(find.text(option).last);
  await tester.pumpAndSettle();
}

/// A profile with two tables in Matrix rooms.
ProfileDoc matrixDoc(String name) => ProfileDoc(
  name: name,
  model: 'some-model',
  baseUrl: null,
  host: 'Nemo',
  aiNames: const ['Fish'],
  limits: const Limits(translationTokensPerDay: 100000, questionsPerGuestPerDay: 10),
  rooms: const [
    Room(
      passThrough: ['English'],
      contextLines: 10,
      seats: [
        Seat(door: matrixDoor, channel: '!deutsch:example.org', lang: 'German', owner: 'Nemo'),
        Seat(door: matrixDoor, channel: '!russisch:example.org', lang: 'Russian', owner: 'Robin'),
      ],
    ),
  ],
  people: const [
    Person(name: 'Nemo', matrix: '@nemo:example.org', lang: 'German'),
    Person(name: 'Robin', matrix: '@robin:example.org', id: '7', lang: 'Russian', invited: true),
  ],
);

/// A conversation at two doors: the host reads German in a Discord channel,
/// his guest English in a Matrix room.
ProfileDoc mixedDoc(String name) => ProfileDoc(
  name: name,
  model: 'some-model',
  baseUrl: null,
  host: 'Nemo',
  aiNames: const ['Fish'],
  limits: const Limits(translationTokensPerDay: 100000, questionsPerGuestPerDay: 10),
  rooms: const [
    Room(
      passThrough: ['English'],
      contextLines: 10,
      seats: [
        Seat(channel: '111', lang: 'German', owner: 'Nemo'),
        Seat(door: matrixDoor, channel: '!english:example.org', lang: 'English', owner: 'Robin'),
      ],
    ),
  ],
  people: const [
    Person(name: 'Nemo', id: '100', lang: 'German'),
    Person(name: 'Robin', matrix: '@robin:example.org', lang: 'English', invited: true),
  ],
);

void main() {
  group('what goes to the program and back', () {
    test('a person carries an id at each door, and only what is there goes out', () {
      const both = Person(name: 'Robin', id: '7', matrix: '@robin:example.org');
      expect(both.toJson()['discord'], '7');
      expect(both.toJson()['matrix'], '@robin:example.org');
      expect(both.idAt(discordDoor), '7');
      expect(both.idAt(matrixDoor), '@robin:example.org');
      final back = Person.fromJson(both.toJson());
      expect(back.id, '7');
      expect(back.matrix, '@robin:example.org');
      // An older program refuses fields it does not know.
      expect(const Person(id: '7').toJson().containsKey('matrix'), isFalse);
      // What the program names with `null` is not an ID.
      expect(Person.fromJson({'name': 'Robin', 'discord': null, 'matrix': null}).matrix, '');
    });

    test('a profile points at a person by name, else by the id they have', () {
      expect(const Person(name: 'Robin', matrix: '@robin:example.org').ref, 'Robin');
      expect(const Person(matrix: '@robin:example.org').ref, '@robin:example.org');
      expect(const Person(id: '7', matrix: '@robin:example.org').ref, '7');
      final doc = matrixDoc('tea');
      expect(doc.person('@robin:example.org')?.name, 'Robin');
      expect(doc.person('7')?.name, 'Robin');
      expect(doc.isHost(doc.people.first), isTrue);
      expect(doc.isHost(doc.people.last), isFalse);
    });

    test('the door of a profile is the door of its tables', () {
      expect(matrixDoc('tea').door, matrixDoor);
      expect(docOf('study').door, discordDoor);
      expect(ProfileDoc.blank().door, discordDoor);
      final json = matrixDoc('tea').toJson();
      final seats = (json['rooms'] as List).first['seats'] as List;
      expect(seats.map((seat) => seat['door']), ['matrix', 'matrix']);
      expect(ProfileDoc.fromJson(json).toJson(), json);
    });

    test('the card says that a Matrix room is encrypted only up to the fish', () {
      expect(
        connectionText(matrixDoc('tea').rooms.single),
        'Matrix ⇄ Matrix · end-to-end encrypted up to the fish',
      );
    });

    test('the status of the Matrix account names the account and no secret', () {
      final status = MatrixStatus.fromJson({
        'logged_in': true,
        'user': '@fish:example.org',
        'homeserver': 'https://matrix.example.org/',
      });
      expect(status.loggedIn, isTrue);
      expect(status.user, '@fish:example.org');
      final out = MatrixStatus.fromJson({'logged_in': false, 'user': null, 'homeserver': null});
      expect(out.loggedIn, isFalse);
      expect(out.user, isNull);
      // Without the question to the server nothing is said about the device.
      expect(status.device, isNull);
      final asked = MatrixStatus.fromJson({
        'logged_in': true,
        'user': '@fish:example.org',
        'device': 'unknown',
        'device_note': 'cannot reach the Matrix server',
      });
      expect(asked.device, deviceUnknown);
      expect(asked.deviceNote, 'cannot reach the Matrix server');
      // An older program does not name the entry: then it is not logged in.
      expect(const KeyStatus({'discord': true}).matrix, isFalse);
      expect(const KeyStatus({'matrix': true}).matrix, isTrue);
    });

    test('shared rooms carry their door and the Matrix ids, never an invitation', () {
      final text = shareRoomsText(matrixDoc('tea'));
      expect(text, contains('"door": "matrix"'));
      expect(text, contains('@robin:example.org'));
      final read = readSharedRooms(text)!;
      expect(read.rooms.single.seats.map((seat) => seat.door), [matrixDoor, matrixDoor]);
      expect(read.people.last.matrix, '@robin:example.org');
      expect(read.people.last.id, '7');
      expect(read.people.every((person) => !person.invited), isTrue);
    });
  });

  group('the Matrix account of the fish', () {
    testWidgets('logging in sends the user id and the password once and shows neither', (
      tester,
    ) async {
      final fake = FakeCli(entries: [entryOf(docOf('study'))]);
      await open(tester, fake);
      // The account has its own window, behind its own indicator. The other
      // secrets are not there.
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      expect(find.text('Matrix account'), findsOneWidget);
      expect(find.byKey(const ValueKey('secret-row-discord')), findsNothing);
      expect(find.byKey(const ValueKey('secret-row-openai')), findsNothing);
      expect(find.text('not logged in'), findsOneWidget);

      const password = 'not-a-real-password';
      await tester.ensureVisible(find.byKey(const ValueKey('matrix-user')));
      await tester.enterText(find.byKey(const ValueKey('matrix-user')), ' @fish:example.org ');
      await tester.enterText(find.byKey(const ValueKey('matrix-password')), password);
      await tester.tap(find.byKey(const ValueKey('matrix-login')));
      await tester.pumpAndSettle();

      expect(fake.matrixLogins, [(user: '@fish:example.org', password: password)]);
      // Without a recovery key none goes along.
      expect(fake.matrixRecoveries, ['']);
      expect(find.text('logged in as @fish:example.org'), findsOneWidget);
      // After that the password is nowhere in the window any more.
      expect(find.textContaining('not-a-real'), findsNothing);
      for (final field in tester.widgetList<EditableText>(find.byType(EditableText))) {
        expect(field.controller.text, isNot(contains('not-a-real')));
      }
      // What the program remarks on it is shown.
      expect(find.textContaining('could not be cross-signed'), findsOneWidget);
      // The fields for logging in are gone; logging out is there instead.
      expect(find.byKey(const ValueKey('matrix-login')), findsNothing);
      expect(find.byKey(const ValueKey('matrix-logout')), findsOneWidget);

      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      expect(find.text('Matrix: logged in'), findsOneWidget);
    });

    testWidgets('a recovery key goes along with the login once and is shown nowhere', (
      tester,
    ) async {
      final fake = FakeCli(entries: [entryOf(docOf('study'))]);
      await open(tester, fake);
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('matrix-user')));
      await tester.enterText(find.byKey(const ValueKey('matrix-user')), '@fish:example.org');
      await tester.enterText(find.byKey(const ValueKey('matrix-password')), 'not-a-real-password');
      await tester.enterText(find.byKey(const ValueKey('matrix-recovery')), ' not a real key ');
      // Hidden like the password.
      expect(
        tester.widget<TextField>(find.byKey(const ValueKey('matrix-recovery'))).obscureText,
        isTrue,
      );
      await tester.tap(find.byKey(const ValueKey('matrix-login')));
      await tester.pumpAndSettle();

      expect(fake.matrixRecoveries, ['not a real key']);
      expect(find.textContaining('not a real key'), findsNothing);
      for (final field in tester.widgetList<EditableText>(find.byType(EditableText))) {
        expect(field.controller.text, isNot(contains('not a real')));
      }
    });

    testWidgets('a login the program refuses says why and stores nothing', (tester) async {
      final fake = FakeCli(entries: [entryOf(docOf('study'))])
        ..matrixLoginError = 'the Matrix login failed: wrong password';
      await open(tester, fake);
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('matrix-user')));
      await tester.enterText(find.byKey(const ValueKey('matrix-user')), '@fish:example.org');
      await tester.enterText(find.byKey(const ValueKey('matrix-password')), 'not-a-real-password');
      await tester.tap(find.byKey(const ValueKey('matrix-login')));
      await tester.pumpAndSettle();

      expect(find.text('the Matrix login failed: wrong password'), findsOneWidget);
      expect(find.text('not logged in'), findsOneWidget);
      expect(textOf(tester, const ValueKey('matrix-password')), isEmpty);
      // The ID stays: it is not a secret, and nobody likes typing it twice.
      expect(textOf(tester, const ValueKey('matrix-user')), '@fish:example.org');
    });

    testWidgets('without a user id or a password nothing is sent', (tester) async {
      final fake = FakeCli(entries: [entryOf(docOf('study'))]);
      await open(tester, fake);
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('matrix-login')));
      await tester.tap(find.byKey(const ValueKey('matrix-login')));
      await tester.pumpAndSettle();
      expect(fake.matrixLogins, isEmpty);
      expect(find.text('Enter the user ID of the fish and its password.'), findsOneWidget);
    });

    testWidgets('logging out asks first and says what is lost', (tester) async {
      final fake = FakeCli(
        entries: [entryOf(matrixDoc('tea'))],
        keys: const KeyStatus({'openai': true, 'discord': true, 'matrix': true}),
      )..matrix = const MatrixStatus(loggedIn: true, user: '@fish:example.org');
      await open(tester, fake);
      await tester.tap(find.text('Matrix: logged in'));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('matrix-logout')));
      await tester.tap(find.byKey(const ValueKey('matrix-logout')));
      await tester.pumpAndSettle();
      expect(fake.matrixLogouts, 0);
      expect(find.text('Log the fish out of Matrix?'), findsOneWidget);
      expect(find.textContaining('cannot read what was written before'), findsOneWidget);

      await tester.tap(find.widgetWithText(FilledButton, 'Log out'));
      await tester.pumpAndSettle();
      expect(fake.matrixLogouts, 1);
      expect(find.text('not logged in'), findsOneWidget);
      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      // A profile stands at Matrix, and the fish is not logged in there: now
      // something is missing, and the title bar says so.
      expect(find.text('Matrix: not logged in'), findsOneWidget);
    });

    testWidgets('an older program that knows no Matrix leaves the window usable', (tester) async {
      final fake = FakeCli(entries: [entryOf(docOf('study'))])
        ..matrixUnknown = "unrecognized subcommand 'matrix'";
      await open(tester, fake);
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      expect(find.text('this program does not know Matrix'), findsOneWidget);
      expect(find.byKey(const ValueKey('matrix-login')), findsNothing);
      // No error of the window: the other secrets keep working.
      expect(find.textContaining('unrecognized'), findsNothing);
      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('chip-bot-token')));
      await tester.pumpAndSettle();
      expect(find.textContaining('unrecognized'), findsNothing);
      expect(find.byKey(const ValueKey('store-discord')), findsOneWidget);
    });

    // Nemesus on 23 November 2026 (translated from German), after the login
    // with the recovery key: "A tick that the bot is authorised, as a
    // permanent indicator, would be nice."
    FakeCli loggedIn(String? device) => FakeCli(
        entries: [entryOf(matrixDoc('tea'))],
        keys: const KeyStatus({'openai': true, 'discord': true, 'matrix': true}),
      )
      ..matrix = const MatrixStatus(loggedIn: true, user: '@fish:example.org')
      ..matrixDevice = device;

    testWidgets('a device its account has signed gets its check, in the title bar and the window', (
      tester,
    ) async {
      await open(tester, loggedIn(deviceVerified));
      expect(find.text('Matrix: verified'), findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('chip-matrix')),
          matching: find.byIcon(Icons.verified_outlined),
        ),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      expect(find.text('Verified device of its account'), findsOneWidget);
    });

    testWidgets('an unverified device stays at logged in and says how to change that', (
      tester,
    ) async {
      await open(tester, loggedIn(deviceUnverified));
      expect(find.text('Matrix: logged in'), findsOneWidget);
      expect(find.byIcon(Icons.verified_outlined), findsNothing);
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      expect(find.textContaining('Not a verified device'), findsOneWidget);
      expect(find.textContaining('recovery key of the account'), findsOneWidget);
    });

    // From the first real run on 22 November 2026: the server no longer
    // accepted the access, and the window went on showing "logged in".
    testWidgets('an access the server refuses is not shown as logged in', (tester) async {
      await open(tester, loggedIn(deviceRefused));
      expect(find.text('Matrix: refused'), findsOneWidget);
      expect(find.text('Matrix: logged in'), findsNothing);
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      expect(find.textContaining('no longer accepts this access'), findsOneWidget);
      // The way out is there.
      expect(find.byKey(const ValueKey('matrix-logout')), findsOneWidget);
    });

    testWidgets('a program that says nothing about the device shows no line and no check', (
      tester,
    ) async {
      await open(tester, loggedIn(null));
      expect(find.text('Matrix: logged in'), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('matrix-device')), findsNothing);
      expect(find.byKey(const ValueKey('matrix-logout')), findsOneWidget);
    });

    testWidgets('the server is asked once per login, not whenever the overview renews', (
      tester,
    ) async {
      final fake = loggedIn(deviceVerified);
      await open(tester, fake);
      expect(fake.matrixAsks, 1);
      // Another window renews the overview but does not ask the server.
      await tester.tap(find.byKey(const ValueKey('chip-bot-token')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      expect(fake.matrixAsks, 1);
      // The window of the account asks itself, and after it the title bar again.
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      expect(fake.matrixAsks, 2);
      fake.matrixDevice = deviceRefused;
      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      expect(fake.matrixAsks, 3);
      expect(find.text('Matrix: refused'), findsOneWidget);
    });
  });

  group('the door of a profile', () {
    testWidgets('a Matrix profile opens with its rooms and ids and goes back out unchanged', (
      tester,
    ) async {
      final fake = FakeCli(entries: [entryOf(matrixDoc('tea'))]);
      await open(tester, fake);
      expect(
        inCard('tea', find.textContaining('Matrix ⇄ Matrix · end-to-end encrypted up to the fish')),
        findsOneWidget,
      );
      await tester.tap(inCard('tea', find.text('Edit')));
      await tester.pumpAndSettle();

      expect(find.text('Your Matrix user ID'), findsOneWidget);
      expect(find.text('Matrix room ID'), findsNWidgets(2));
      expect(find.text('Matrix user ID'), findsNWidgets(2));
      expect(find.text('Discord channel ID'), findsNothing);
      expect(textOf(tester, const ValueKey('seat-0-1-channel')), '!russisch:example.org');
      expect(textOf(tester, const ValueKey('person-1-matrix')), '@robin:example.org');
      expect(find.byKey(const ValueKey('person-1-discord')), findsNothing);

      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      // The Discord ID, which was in no field, is still there too.
      expect(fake.saved.single.toJson(), matrixDoc('tea').toJson());
    });

    // Decided by Nemesus on 23 November 2026: the door is chosen per table, no
    // longer once per profile under General.
    testWidgets('moving every table to Matrix renames the fields and saves them at that door', (
      tester,
    ) async {
      final fake = FakeCli(
        entries: [
          entryOf(
            docOf(
              'study',
              people: const [Person(name: 'Robin', id: '200', lang: 'Russian')],
            ),
          ),
        ],
      );
      await open(tester, fake);
      await tester.tap(inCard('study', find.text('Edit')));
      await tester.pumpAndSettle();
      expect(find.text('Your Discord user ID'), findsOneWidget);
      expect(find.byKey(const ValueKey('field-door')), findsNothing, reason: 'no door per profile');
      expect(textOf(tester, const ValueKey('person-0-discord')), '200');
      expect(find.byKey(const ValueKey('person-0-matrix')), findsNothing);

      await choose(tester, 'seat-0-0-door', 'Matrix');
      await choose(tester, 'seat-0-1-door', 'Matrix');
      expect(find.text('Your Matrix user ID'), findsOneWidget);
      expect(find.text('Matrix room ID'), findsNWidgets(2));
      // At the new door Robin has no ID yet; her field for Discord is gone
      // because no table stands there any more.
      expect(textOf(tester, const ValueKey('person-0-matrix')), isEmpty);
      expect(find.byKey(const ValueKey('person-0-discord')), findsNothing);

      await tester.enterText(find.byKey(const ValueKey('field-host')), '@nemo:example.org');
      await tester.ensureVisible(find.byKey(const ValueKey('seat-0-0-channel')));
      await tester.enterText(find.byKey(const ValueKey('seat-0-0-channel')), '!a:example.org');
      await tester.enterText(find.byKey(const ValueKey('seat-0-1-channel')), '!b:example.org');
      await tester.ensureVisible(find.byKey(const ValueKey('person-0-matrix')));
      await tester.enterText(find.byKey(const ValueKey('person-0-matrix')), '@robin:example.org');
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final doc = fake.saved.single;
      expect(doc.door, matrixDoor);
      expect(doc.rooms.single.seats.map((seat) => seat.door), [matrixDoor, matrixDoor]);
      expect(doc.rooms.single.seats.map((seat) => seat.channel), ['!a:example.org', '!b:example.org']);
      expect(doc.host, '@nemo:example.org');
      // Robin now carries an ID at both doors; the one of Discord was not lost
      // in the switch.
      expect(doc.people.single.matrix, '@robin:example.org');
      expect(doc.people.single.id, '200');
    });

    testWidgets('switching the door of a table there and back changes nothing', (tester) async {
      final fake = FakeCli(entries: [entryOf(tablesDoc('pair'))]);
      await open(tester, fake);
      await tester.tap(inCard('pair', find.text('Edit')));
      await tester.pumpAndSettle();
      await choose(tester, 'seat-0-1-door', 'Matrix');
      await choose(tester, 'seat-0-1-door', 'Discord');
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(fake.saved.single.toJson(), tablesDoc('pair').toJson());
    });

    testWidgets('a new profile starts at Discord, as before', (tester) async {
      final fake = FakeCli(entries: []);
      await open(tester, fake);
      await tester.tap(find.text('New profile'));
      await tester.pumpAndSettle();
      expect(find.text('Your Discord user ID'), findsOneWidget);
      expect(find.text('Discord channel ID'), findsNWidgets(2));
      expect(find.text('Matrix user ID'), findsNothing);
    });
  });

  // Since 23 November 2026: a conversation whose tables stand at different
  // doors.
  group('a mixed room', () {
    testWidgets('opens with a door at every table and goes back out unchanged', (tester) async {
      final fake = FakeCli(entries: [entryOf(mixedDoc('bridge'))]);
      await open(tester, fake);
      // The card says over which doors the room runs and where it is open.
      expect(
        inCard(
          'bridge',
          find.textContaining('Discord ⇄ Matrix · not end-to-end encrypted on Discord'),
        ),
        findsOneWidget,
      );
      await tester.tap(inCard('bridge', find.text('Edit')));
      await tester.pumpAndSettle();

      expect(find.text('Your user ID'), findsOneWidget);
      expect(find.text('Discord channel ID'), findsOneWidget);
      expect(find.text('Matrix room ID'), findsOneWidget);
      // Every person has one ID field per door.
      expect(find.text('Discord user ID'), findsNWidgets(2));
      expect(find.text('Matrix user ID'), findsNWidgets(2));
      expect(textOf(tester, const ValueKey('person-0-discord')), '100');
      expect(textOf(tester, const ValueKey('person-0-matrix')), isEmpty);
      expect(textOf(tester, const ValueKey('person-1-matrix')), '@robin:example.org');

      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(fake.saved.single.toJson(), mixedDoc('bridge').toJson());
    });

    testWidgets('can be made from a Discord profile by moving one table to Matrix', (
      tester,
    ) async {
      final fake = FakeCli(
        entries: [
          entryOf(
            docOf(
              'study',
              people: const [Person(name: 'Robin', id: '200', lang: 'Russian')],
            ),
          ),
        ],
      );
      await open(tester, fake);
      await tester.tap(inCard('study', find.text('Edit')));
      await tester.pumpAndSettle();
      final before = fake.entries.single.doc!;

      await choose(tester, 'seat-0-1-door', 'Matrix');
      expect(find.text('Your user ID'), findsOneWidget);
      expect(find.text('Discord channel ID'), findsOneWidget);
      expect(find.text('Matrix room ID'), findsOneWidget);
      // Robin's Discord ID stays, and a field for Matrix is added.
      expect(textOf(tester, const ValueKey('person-0-discord')), '200');
      expect(textOf(tester, const ValueKey('person-0-matrix')), isEmpty);

      await tester.ensureVisible(find.byKey(const ValueKey('seat-0-1-channel')));
      await tester.enterText(find.byKey(const ValueKey('seat-0-1-channel')), '!b:example.org');
      await tester.ensureVisible(find.byKey(const ValueKey('person-0-matrix')));
      await tester.enterText(find.byKey(const ValueKey('person-0-matrix')), '@robin:example.org');
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final doc = fake.saved.single;
      expect(doc.doors, {discordDoor, matrixDoor});
      expect(doc.rooms.single.seats.map((seat) => seat.door), [discordDoor, matrixDoor]);
      expect(doc.rooms.single.seats[0].channel, before.rooms.single.seats[0].channel);
      expect(doc.rooms.single.seats[1].channel, '!b:example.org');
      expect(doc.host, before.host, reason: 'the host keeps the id he has');
      expect(doc.people.single.id, '200');
      expect(doc.people.single.matrix, '@robin:example.org');
    });

    testWidgets('a new table starts at the door of the table above it', (tester) async {
      final fake = FakeCli(entries: [entryOf(mixedDoc('bridge'))]);
      await open(tester, fake);
      await tester.tap(inCard('bridge', find.text('Edit')));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.text('Add seat'));
      await tester.tap(find.text('Add seat'));
      await tester.pumpAndSettle();
      expect(find.text('Matrix room ID'), findsNWidgets(2));
      expect(find.text('Discord channel ID'), findsOneWidget);
    });

    testWidgets('makes the title bar warn while the fish is not logged in to Matrix', (
      tester,
    ) async {
      await open(tester, FakeCli(entries: [entryOf(mixedDoc('bridge'))]));
      expect(find.text('Matrix: not logged in'), findsOneWidget);
    });
  });

  group('the title bar', () {
    // Since 23 November 2026 every secret has its own window, and the
    // indicator is the way there. So it is always there; as long as nobody
    // uses Matrix, it does not say that something is missing.
    testWidgets('leads to the Matrix account without warning while nobody uses it', (
      tester,
    ) async {
      await open(tester, FakeCli(entries: [entryOf(docOf('study'))]));
      expect(find.byKey(const ValueKey('chip-matrix')), findsOneWidget);
      expect(find.textContaining('Matrix:'), findsNothing);
      await tester.tap(find.byKey(const ValueKey('chip-matrix')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('matrix-login')), findsOneWidget);
    });

    testWidgets('warns when a profile stands at Matrix and the fish is not logged in', (
      tester,
    ) async {
      await open(tester, FakeCli(entries: [entryOf(matrixDoc('tea'))]));
      expect(find.text('Matrix: not logged in'), findsOneWidget);
    });

    testWidgets('shows the login even before any profile uses it', (tester) async {
      final fake = FakeCli(
        entries: [entryOf(docOf('study'))],
        keys: const KeyStatus({'openai': true, 'discord': true, 'matrix': true}),
      );
      await open(tester, fake);
      expect(find.text('Matrix: logged in'), findsOneWidget);
    });
  });
}
