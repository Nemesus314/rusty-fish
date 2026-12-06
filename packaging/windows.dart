// Builds the Windows package for download: a folder to unpack and start, and
// from it a ZIP file.
//
// Nemesus on 24 November 2026 (translated from German): "If someone now
// wants to download the fish for Windows, is there a way to do that without
// building?" The first reader of the repository is not a developer.
//
// How to call it, from the folder of the repository:
//
//     dart run packaging/windows.dart
//
// Written in Dart because Dart is already there with Flutter: whoever can
// build the window can also build the package, without another tool.
//
// What is in the package, and why:
// - The window, as `flutter build windows --release` builds it, and
//   `rusty-fish.exe` next to it; that is where the window looks for the fish.
// - Three files of Microsoft's C++ runtime. They come from the folder that
//   Microsoft ships with the build tools for redistribution, not from the
//   Windows of this machine.
// - `LICENSE`, `GUIDE.md` and a readme file with the address of the source
//   code and the commit it was built from: whoever passes the program on
//   names where its source code is.
// - The notices of the third-party parts. Almost all of them require that
//   their license text comes with the finished program.
//
// Named limits:
// - The program is not signed; Windows warns at the first start. The readme
//   file says so.
// - The notices of the fish's parts come from the files each part brings
//   along itself (LICENSE, COPYING, NOTICE and the like). If one brings none,
//   it is in a list of its own with the license it states. The Rust standard
//   library is named, its parts not one by one.
// - Which files of the runtime the window needs is not derived: a folder
//   with these three ran on 22 November 2026 on a laptop without developer
//   tools. Whether Microsoft's runtime was installed there anyway is not
//   measured; the package has not run on a Windows entirely without it.

import 'dart:convert';
import 'dart:io';

const address = 'https://github.com/Nemesus314/rusty-fish';

/// The files of Microsoft's runtime that go along.
const runtime = ['msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll'];

Future<void> main(List<String> arguments) async {
  final repo = Directory.current;
  if (!File('${repo.path}/Cargo.toml').existsSync() || !Directory('${repo.path}/desk').existsSync()) {
    fail('run this from the folder of the repository: dart run packaging/windows.dart');
  }
  final version = RegExp(r'^version = "([^"]+)"', multiLine: true)
      .firstMatch(File('${repo.path}/Cargo.toml').readAsStringSync())
      ?.group(1);
  if (version == null) fail('cannot read the version from Cargo.toml');

  // The package names the commit it is built from. With open changes that
  // statement would not be true.
  final commit = (await run('git', ['rev-parse', 'HEAD'])).trim();
  final open = (await run('git', ['status', '--porcelain'])).trim();
  if (open.isNotEmpty && !arguments.contains('--with-open-changes')) {
    fail('there are changes that are not committed; the package names its commit.\n$open');
  }

  // The compiler writes the paths of the source files into the program, for
  // its error messages. Measured on 25 November 2026: in the ordinary build
  // the Windows user name of this machine was in `rusty-fish.exe` 578 times
  // that way. For the package the paths are therefore replaced. That changes
  // the switches of the compiler and with them every part; a build folder of
  // its own keeps the ordinary build free of that.
  final home = Platform.environment['USERPROFILE'];
  if (home == null || home.isEmpty) fail('cannot tell the folder of this user (USERPROFILE)');
  final building = '${repo.path}\\target\\package-build';
  say('building the fish');
  await run(
    'cargo',
    ['build', '--release', '--locked', '-p', 'rusty-fish', '--target-dir', building],
    environment: {
      // With the separator 0x1f, so that a path with spaces stays whole.
      'CARGO_ENCODED_RUSTFLAGS': ['--remap-path-prefix=$home=~', '--remap-path-prefix=${repo.path}=rusty-fish'].join('\x1f'),
      // The same for the parts in C: their error messages carry the path of the
      // source file, and the switch above applies to Rust only. Measured on
      // 25 November 2026: without this the paths of aws-lc-sys stayed in the
      // program. The switch is one of Microsoft's compiler; it cuts off the
      // beginning of the path.
      'CFLAGS': '/d1trimfile:$home\\',
    },
    show: true,
  );
  final fish = File('$building\\release\\rusty-fish.exe');
  final user = home.split(RegExp(r'[\\/]')).last;
  if (latin1.decode(fish.readAsBytesSync()).contains(user)) {
    fail('rusty-fish.exe still carries the name of this user ($user) in its paths');
  }
  say('building the window');
  // In a copy in a place that says nothing about this machine. Since the
  // window carries a part with machine code of its own (`file_selector`,
  // 25 November 2026), Flutter writes into it the place of a file that it
  // creates while building
  // (`…/desk/.dart_tool/flutter_build/dart_plugin_registrant.dart`). Measured
  // on 26 November 2026: built in the repository, its whole path was in
  // `data/app.so` that way. The folder of the public files carries no name of
  // a user. What is copied is what git knows or would know: no build output.
  final public = Platform.environment['PUBLIC'];
  if (public == null || public.isEmpty) fail('cannot tell the folder for everyone (PUBLIC)');
  final neutral = Directory('$public\\rusty-fish-build');
  if (neutral.existsSync()) neutral.deleteSync(recursive: true);
  final listed = await run('git', ['ls-files', '-co', '--exclude-standard', '--', 'desk']);
  for (final line in const LineSplitter().convert(listed)) {
    if (line.trim().isEmpty) continue;
    final target = File('${neutral.path}\\${line.replaceAll('/', '\\')}');
    target.parent.createSync(recursive: true);
    File('${repo.path}\\${line.replaceAll('/', '\\')}').copySync(target.path);
  }
  await run('flutter', ['build', 'windows', '--release'], directory: '${neutral.path}\\desk', show: true);

  final name = 'RustyFish-$version-windows-x64';
  final packages = Directory('${repo.path}/target/package');
  final out = Directory('${packages.path}/$name');
  if (out.existsSync()) out.deleteSync(recursive: true);
  out.createSync(recursive: true);

  say('putting the folder together');
  copyTree(Directory('${neutral.path}\\desk\\build\\windows\\x64\\runner\\Release'), out);
  neutral.deleteSync(recursive: true);
  copy(fish.path, '${out.path}/rusty-fish.exe');
  final from = runtimeFolder();
  for (final file in runtime) {
    copy('${from.path}/$file', '${out.path}/$file');
  }
  copy('${repo.path}/LICENSE', '${out.path}/LICENSE');
  copy('${repo.path}/GUIDE.md', '${out.path}/GUIDE.md');
  File('${out.path}/README.txt').writeAsStringSync(
    File('${repo.path}/packaging/README-windows.txt')
        .readAsStringSync()
        .replaceAll('{version}', version)
        .replaceAll('{commit}', commit),
  );

  say('collecting the notices of the parts');
  final notices = await noticesOfTheFish(version, commit);
  File('${out.path}/THIRD-PARTY-NOTICES.txt').writeAsStringSync(notices.text);
  final window = File('${out.path}/data/flutter_assets/NOTICES.Z');
  if (!window.existsSync()) fail('the window has no notices (${window.path})');
  File('${out.path}/THIRD-PARTY-NOTICES-window.txt').writeAsStringSync(
    'Notices of the parts the window (rusty_fish_desk.exe) is built from,\n'
    'as Flutter collects them. Rusty Fish $version.\n\n'
    '${utf8.decode(gzip.decode(window.readAsBytesSync()))}',
  );

  // Neither this user's folder nor that of the repository in any file of the
  // package, in any spelling. For the fish alone the test already existed;
  // since 26 November 2026 it applies to everything that goes out.
  final traces = <String>[];
  final needles = <String>{
    for (final path in [home, repo.path]) ...[
      path,
      path.replaceAll('\\', '/'),
      path.replaceAll('/', '\\'),
    ],
  };
  for (final file in out.listSync(recursive: true).whereType<File>()) {
    final bytes = file.readAsBytesSync();
    final plain = latin1.decode(bytes);
    // Windows also writes paths into programs with two bytes per character.
    final wide = String.fromCharCodes([
      for (var i = 0; i + 1 < bytes.length; i += 2) bytes[i] | (bytes[i + 1] << 8),
    ]);
    final shifted = String.fromCharCodes([
      for (var i = 1; i + 1 < bytes.length; i += 2) bytes[i] | (bytes[i + 1] << 8),
    ]);
    if (needles.any((needle) => plain.contains(needle) || wide.contains(needle) || shifted.contains(needle))) {
      traces.add(file.path.substring(out.path.length + 1));
    }
  }
  if (traces.isNotEmpty) {
    fail('the package still carries paths of this machine:\n${traces.join('\n')}');
  }

  // Windows comes with a tar that writes ZIP files.
  final zip = File('${packages.path}/$name.zip');
  if (zip.existsSync()) zip.deleteSync();
  await run(r'C:\Windows\System32\tar.exe', ['-a', '-cf', '$name.zip', name], directory: packages.path);
  final sum = RegExp(r'^[0-9a-f]{64}$', multiLine: true)
      .firstMatch(await run('certutil', ['-hashfile', zip.path, 'SHA256']))
      ?.group(0);

  say('done');
  stdout.writeln('folder:  ${out.path}');
  stdout.writeln('file:    ${zip.path} (${zip.lengthSync()} bytes)');
  stdout.writeln('sha256:  $sum');
  stdout.writeln('version: $version, commit $commit');
  stdout.writeln('runtime: ${from.path}');
  stdout.writeln(
    'parts:   ${notices.packages} packages, ${notices.texts} different license texts, '
    '${notices.without} packages without a license file of their own',
  );
}

/// The folder Microsoft's runtime comes from: the one that Microsoft ships
/// with the build tools for redistribution. If there are several, the newest.
Directory runtimeFolder() {
  final found = <Directory>[];
  for (final base in [r'C:\Program Files\Microsoft Visual Studio', r'C:\Program Files (x86)\Microsoft Visual Studio']) {
    final studio = Directory(base);
    if (!studio.existsSync()) continue;
    for (final year in studio.listSync().whereType<Directory>()) {
      for (final edition in year.listSync().whereType<Directory>()) {
        final redist = Directory('${edition.path}\\VC\\Redist\\MSVC');
        if (!redist.existsSync()) continue;
        for (final toolset in redist.listSync().whereType<Directory>()) {
          final x64 = Directory('${toolset.path}\\x64');
          if (!x64.existsSync()) continue;
          for (final crt in x64.listSync().whereType<Directory>()) {
            final isCrt = crt.path.toUpperCase().endsWith('.CRT');
            if (isCrt && runtime.every((file) => File('${crt.path}\\$file').existsSync())) {
              found.add(crt);
            }
          }
        }
      }
    }
  }
  if (found.isEmpty) {
    fail(
      'cannot find the Visual C++ runtime that Microsoft ships for redistribution '
      r'(…\VC\Redist\MSVC\<version>\x64\Microsoft.VC143.CRT)',
    );
  }
  found.sort((a, b) => a.path.compareTo(b.path));
  return found.last;
}

class Notices {
  Notices(this.text, this.packages, this.texts, this.without);
  final String text;
  final int packages;
  final int texts;
  final int without;
}

/// The notices of all third-party parts `rusty-fish.exe` is built from: what
/// Cargo really builds into it for Windows, without the parts needed only
/// for building or only in tests.
Future<Notices> noticesOfTheFish(String version, String commit) async {
  final metadata =
      jsonDecode(
            await run('cargo', [
              'metadata',
              '--format-version',
              '1',
              '--locked',
              '--filter-platform',
              'x86_64-pc-windows-msvc',
            ]),
          )
          as Map<String, dynamic>;
  final byId = {for (final p in metadata['packages'] as List) (p as Map)['id'] as String: p};
  final members = (metadata['workspace_members'] as List).cast<String>().toSet();
  final nodes = {
    for (final n in (metadata['resolve'] as Map)['nodes'] as List) (n as Map)['id'] as String: n,
  };

  final start = members.firstWhere(
    (id) => byId[id]!['name'] == 'rusty-fish',
    orElse: () => fail('cannot find the package rusty-fish'),
  );
  final seen = <String>{start};
  final queue = [start];
  while (queue.isNotEmpty) {
    final node = nodes[queue.removeLast()]!;
    for (final dep in node['deps'] as List) {
      // `kind` is missing for an ordinary part; "build" and "dev" do not get
      // into the finished program.
      final built = (dep['dep_kinds'] as List).any((kind) => (kind as Map)['kind'] == null);
      final id = dep['pkg'] as String;
      if (built && seen.add(id)) queue.add(id);
    }
  }

  final foreign =
      seen.where((id) => !members.contains(id)).map((id) => byId[id]!).toList()..sort(
        (a, b) =>
            '${a['name']} ${a['version']}'.toLowerCase().compareTo('${b['name']} ${b['version']}'.toLowerCase()),
      );

  // Identical texts appear once, with all the parts that carry them.
  final texts = <String, List<String>>{};
  final without = <String>[];
  final isNotice = RegExp(r'^(licen[sc]e|copying|notice|unlicense|copyright)', caseSensitive: false);
  for (final package in foreign) {
    final label = '${package['name']} ${package['version']}';
    final folder = File(package['manifest_path'] as String).parent;
    final files =
        folder.listSync().whereType<File>().where((file) {
          final name = file.uri.pathSegments.last;
          return isNotice.hasMatch(name) && file.lengthSync() < 300 * 1024;
        }).toList()..sort((a, b) => a.path.compareTo(b.path));
    var any = false;
    for (final file in files) {
      final String text;
      try {
        text = file.readAsStringSync().replaceAll('\r\n', '\n').trim();
      } on FileSystemException {
        continue; // no text
      }
      if (text.isEmpty) continue;
      texts.putIfAbsent(text, () => []).add('$label (${file.uri.pathSegments.last})');
      any = true;
    }
    if (!any) without.add('$label: ${package['license'] ?? 'no license named'}');
  }

  final out = StringBuffer()
    ..writeln('Notices of the parts the fish (rusty-fish.exe) is built from')
    ..writeln('Rusty Fish $version, commit $commit')
    ..writeln()
    ..writeln('rusty-fish.exe is built from the ${foreign.length} packages listed below, written by')
    ..writeln('others, each under the license named next to it. Their license texts follow')
    ..writeln('the list; a text that several packages share is printed once. This file was')
    ..writeln('made by packaging/windows.dart from what `cargo metadata` names for Windows.')
    ..writeln('The list errs on the side of too many: it names a few packages that Cargo')
    ..writeln('resolves for this program without building them into it.')
    ..writeln()
    ..writeln('It also contains the Rust standard library, under MIT OR Apache-2.0,')
    ..writeln('copyright The Rust Project contributors: https://www.rust-lang.org/policies/licenses')
    ..writeln()
    ..writeln('PACKAGES')
    ..writeln();
  for (final package in foreign) {
    out.writeln(
      '${package['name']} ${package['version']}  |  ${package['license'] ?? 'see its files'}'
      '${package['repository'] == null ? '' : '  |  ${package['repository']}'}',
    );
  }
  if (without.isNotEmpty) {
    out
      ..writeln()
      ..writeln('PACKAGES THAT BRING NO LICENSE FILE OF THEIR OWN')
      ..writeln('For these the license named here applies; its text is among those below.')
      ..writeln();
    without.forEach(out.writeln);
  }
  out
    ..writeln()
    ..writeln('LICENSE TEXTS');
  for (final entry in texts.entries) {
    out
      ..writeln()
      ..writeln('=' * 76)
      ..writeln('Used by: ${entry.value.join(', ')}')
      ..writeln('=' * 76)
      ..writeln()
      ..writeln(entry.key);
  }
  return Notices(out.toString(), foreign.length, texts.length, without.length);
}

/// Runs a command and returns its output. If it fails, the script ends with
/// its message.
Future<String> run(
  String program,
  List<String> arguments, {
  String? directory,
  Map<String, String>? environment,
  bool show = false,
}) async {
  // Through the shell, because under Windows `flutter` and `cargo` need not
  // be an .exe in the strict sense (flutter.bat).
  // The output as bytes, read leniently: a German Windows mixes characters
  // that are not UTF-8 into the messages of the tools, and the package should
  // not fail because of that.
  final result = await Process.run(
    program,
    arguments,
    workingDirectory: directory,
    environment: environment,
    runInShell: true,
    stdoutEncoding: null,
    stderrEncoding: null,
  );
  final said = utf8.decode(result.stdout as List<int>, allowMalformed: true);
  final complained = utf8.decode(result.stderr as List<int>, allowMalformed: true);
  if (result.exitCode != 0) {
    fail('$program ${arguments.join(' ')} failed (${result.exitCode}):\n$said\n$complained');
  }
  if (show) {
    final lines = '$said$complained'.trim().split('\n');
    stdout.writeln('  ${lines.last.trim()}');
  }
  return said;
}

void copy(String from, String to) {
  final file = File(from);
  if (!file.existsSync()) fail('missing: $from');
  file.copySync(to);
}

void copyTree(Directory from, Directory to) {
  if (!from.existsSync()) fail('missing: ${from.path}');
  for (final entry in from.listSync(recursive: true)) {
    final relative = entry.path.substring(from.path.length);
    if (entry is Directory) {
      Directory('${to.path}$relative').createSync(recursive: true);
    } else if (entry is File) {
      File('${to.path}$relative').parent.createSync(recursive: true);
      entry.copySync('${to.path}$relative');
    }
  }
}

void say(String what) => stdout.writeln('== $what');

Never fail(String why) {
  stderr.writeln('packaging: $why');
  exit(1);
}
