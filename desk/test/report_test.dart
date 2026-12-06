// Tests of what has been new on every card since 23 November 2026: two
// buttons that put the status and the log of a profile on the clipboard for
// an AI (without and with the people), and the hints that appear only after
// a click on the ⓘ instead of when the mouse passes over them.

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:rusty_fish_desk/main.dart';
import 'package:rusty_fish_desk/model.dart';
import 'package:rusty_fish_desk/report.dart';

import 'fake_cli.dart';

/// A conversation at two doors, with two people.
ProfileDoc bridge() => const ProfileDoc(
  name: 'bridge',
  model: 'some-model',
  baseUrl: null,
  host: 'Nemo',
  aiNames: ['Fish'],
  limits: Limits(translationTokensPerDay: 100000, questionsPerGuestPerDay: 10),
  rooms: [
    Room(
      passThrough: ['Russian'],
      contextLines: 10,
      seats: [
        Seat(channel: '111', lang: 'German', owner: 'Nemo'),
        Seat(door: matrixDoor, channel: '!english:example.org', lang: 'English', owner: 'Robin'),
      ],
    ),
  ],
  people: [
    Person(name: 'Nemo', id: '100', matrix: '@nemo:example.org', lang: 'German'),
    Person(name: 'Robin', matrix: '@robin:example.org', lang: 'English', invited: true),
  ],
);

const log = [
  '2026-11-23 12:39:47  rusty-fish: connected to Discord as Rusty Fish',
  '2026-11-23 12:39:49  rusty-fish: connected to Matrix as @fish:example.org',
  '2026-11-23 12:58:45  rusty-fish: [bridge] cannot see channel 111: Discord knows no channel '
      'with this id that the bot can see.',
  '2026-11-23 12:59:01  rusty-fish: [bridge] cannot decrypt a message in room '
      '!english:example.org from @robin:example.org: its sender\'s app did not give the fish '
      'the key',
];

Future<void> open(WidgetTester tester, FakeCli fake) async {
  tester.view.physicalSize = const Size(1700, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(DeskApp(cli: fake, refreshEvery: null, today: () => '2026-11-23'));
  await tester.pumpAndSettle();
}

Finder inCard(String profile, Finder what) =>
    find.descendant(of: find.byKey(ValueKey('profile-$profile')), matching: what);

/// Intercepts what the window puts on the clipboard.
List<String> clipboardOf(WidgetTester tester) {
  final copied = <String>[];
  tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (
    call,
  ) async {
    if (call.method == 'Clipboard.setData') {
      copied.add('${(call.arguments as Map)['text']}');
    }
    return null;
  });
  addTearDown(
    () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      null,
    ),
  );
  return copied;
}

void main() {
  group('the text for an AI', () {
    final entry = entryOf(
      bridge(),
      ai: const AiReach(service: 'api.openai.com', place: 'outside'),
    );

    test('without people holds status, rooms, AI and log, and nobody', () {
      final text = reportForAi(
        entry: entry,
        status: 'Running',
        log: log,
        service: 'OpenAI (ChatGPT)',
        withPeople: false,
      );
      expect(text, contains('profile "bridge"'));
      expect(text, contains('Status: Running'));
      // Per room the doors and languages, and over which doors it runs.
      expect(text, contains('- Room 1: Discord, German ⇄ Matrix, English · neutral: Russian'));
      expect(text, contains('Discord ⇄ Matrix · not end-to-end encrypted on Discord'));
      expect(text, contains('AI: OpenAI (ChatGPT) · some-model'));
      expect(text, contains('Sends to an outside service · api.openai.com'));
      expect(text, contains('Log (4 lines'));
      expect(text, contains('cannot see channel 111'));
      // Nobody: no name, no ID of a person, no host.
      expect(text, contains('Left out: the people of this profile'));
      for (final gone in ['Nemo', 'Robin', '@nemo', '@robin', '"100"', 'host']) {
        expect(
          text.replaceAll('and the host.', ''),
          isNot(contains(gone)),
          reason: '$gone must stay out',
        );
      }
      // Not even where a line of the log names an ID.
      expect(text, contains('from @…: its sender'));
      expect(text, contains('connected to Matrix as @…'));
      // The IDs of the tables are in the log, as on the card.
      expect(text, contains('!english:example.org'));
    });

    test('with people adds the whole profile and leaves the log as it is', () {
      final text = reportForAi(
        entry: entry,
        status: 'Stopped',
        log: log,
        runError: 'the Matrix door cannot serve it',
        withPeople: true,
      );
      expect(text, contains('With the full profile'));
      expect(text, contains('Why it is not running: the Matrix door cannot serve it'));
      expect(text, contains('from @robin:example.org: its sender'));
      expect(text, contains('"name": "Robin"'));
      expect(text, contains('"matrix": "@nemo:example.org"'));
      expect(text, contains('"host": "Nemo"'));
    });

    test('says so when there is no log, and gives the reason of a refused profile', () {
      final text = reportForAi(
        entry: brokenEntry('broken', 'configuration: `model` is empty'),
        status: 'Invalid',
        log: const [],
        withPeople: false,
      );
      expect(text, contains('Status: Invalid'));
      expect(text, contains('The program refuses this profile: configuration: `model` is empty'));
      expect(text, contains('Log: empty.'));
    });

    test('never holds a secret: there is none in what it is made from', () {
      // The text is made from the profile and the log. A key or token is in
      // neither of them; the store for those is elsewhere.
      final text = reportForAi(entry: entry, status: 'Running', log: log, withPeople: true);
      expect(text, contains('Never in here: a key, a token, the text of a message.'));
      expect(text.toLowerCase(), isNot(contains('api_key')));
      expect(text.toLowerCase(), isNot(contains('password')));
    });
  });

  group('two buttons on every card', () {
    FakeCli fake() => FakeCli(
      entries: [
        entryOf(bridge(), ai: const AiReach(service: 'api.openai.com', place: 'outside')),
        brokenEntry('broken', 'configuration: `model` is empty'),
      ],
    );

    testWidgets('the first copies status and log without the people', (tester) async {
      final copied = clipboardOf(tester);
      await open(tester, fake());
      await tester.tap(find.byKey(const ValueKey('copy-ai-bridge')));
      await tester.pumpAndSettle();

      expect(copied.single, contains('Status: Stopped'));
      expect(copied.single, contains('Discord, German ⇄ Matrix, English'));
      expect(copied.single, isNot(contains('Robin')));
      // The window says what is in the text and what is not.
      expect(find.textContaining('No people, no key, no token'), findsOneWidget);
    });

    testWidgets('the second copies the full profile and says that it holds the names', (
      tester,
    ) async {
      final copied = clipboardOf(tester);
      await open(tester, fake());
      await tester.tap(find.byKey(const ValueKey('copy-ai-people-bridge')));
      await tester.pumpAndSettle();

      expect(copied.single, contains('"name": "Robin"'));
      expect(find.textContaining('it holds the names you give people'), findsOneWidget);
    });

    testWidgets('what the fish said in this run is in the text', (tester) async {
      final copied = clipboardOf(tester);
      final cli = fake();
      await open(tester, cli);
      await tester.tap(find.byKey(const ValueKey('fish-switch')));
      await tester.pumpAndSettle();
      cli.lastRun!.emit('rusty-fish: [bridge] serving');
      cli.lastRun!.emit('rusty-fish: [bridge] cannot see channel 111: no such channel');
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('copy-ai-bridge')));
      await tester.pumpAndSettle();

      expect(copied.single, contains('Status: Running'));
      expect(copied.single, contains('[bridge] cannot see channel 111: no such channel'));
    });

    testWidgets('a profile the program refuses has only the first', (tester) async {
      final copied = clipboardOf(tester);
      await open(tester, fake());
      expect(find.byKey(const ValueKey('copy-ai-people-broken')), findsNothing);
      await tester.tap(find.byKey(const ValueKey('copy-ai-broken')));
      await tester.pumpAndSettle();
      expect(copied.single, contains('The program refuses this profile'));
    });
  });

  // Nemesus on 23 November 2026 (translated from German): "When one opens the
  // logs, there should be a button there as well to copy the logs."
  group('the opened log', () {
    testWidgets('has a button that copies its lines as they stand', (tester) async {
      final copied = clipboardOf(tester);
      final cli = FakeCli(entries: [entryOf(bridge())]);
      await open(tester, cli);
      // Without a log there is nothing to open.
      expect(find.byKey(const ValueKey('copy-log-bridge')), findsNothing);

      await tester.tap(find.byKey(const ValueKey('fish-switch')));
      await tester.pumpAndSettle();
      cli.lastRun!.emit('rusty-fish: [bridge] serving');
      cli.lastRun!.emit('rusty-fish: [bridge] joined room !english:example.org');
      await tester.pumpAndSettle();
      // While it is closed the button is not there.
      expect(find.byKey(const ValueKey('copy-log-bridge')), findsNothing);

      await tester.tap(inCard('bridge', find.textContaining('Log (2 lines)')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('copy-log-bridge')));
      await tester.pumpAndSettle();

      final lines = copied.single.split('\n');
      expect(lines, hasLength(2));
      expect(lines[0], endsWith('rusty-fish: [bridge] serving'));
      expect(lines[1], endsWith('rusty-fish: [bridge] joined room !english:example.org'));
      // Only the lines: no header, no profile.
      expect(copied.single, isNot(contains('Status:')));
      expect(find.textContaining('Log copied: 2 lines'), findsOneWidget);
    });
  });

  // Nemesus on 23 November 2026 (translated from German), while passing the
  // mouse over the cards: two help texts opened, "I find that very annoying."
  group('what a line cannot say', () {
    testWidgets('appears on a click on the sign at its end, not when the mouse passes', (
      tester,
    ) async {
      await open(
        tester,
        FakeCli(
          entries: [
            entryOf(bridge(), ai: const AiReach(service: 'api.openai.com', place: 'outside')),
          ],
        ),
      );
      // No text that opens when the mouse passes over it.
      expect(find.byTooltip(connectionHint), findsNothing);
      expect(find.byTooltip(aiPlaceHint), findsNothing);
      expect(find.text(connectionHint), findsNothing);
      expect(find.text(aiPlaceHint), findsNothing);

      Finder sign(String key) =>
          find.descendant(of: find.byKey(ValueKey(key)), matching: find.byType(InkWell));

      await tester.tap(sign('hint-door-bridge-0'));
      await tester.pumpAndSettle();
      expect(find.text(connectionHint), findsOneWidget);
      expect(find.text(aiPlaceHint), findsNothing);

      await tester.tap(sign('hint-ai-bridge'));
      await tester.pumpAndSettle();
      expect(find.text(aiPlaceHint), findsOneWidget);

      // A second click takes it away again.
      await tester.tap(sign('hint-door-bridge-0'));
      await tester.pumpAndSettle();
      expect(find.text(connectionHint), findsNothing);
      expect(find.text(aiPlaceHint), findsOneWidget);
    });
  });
}
