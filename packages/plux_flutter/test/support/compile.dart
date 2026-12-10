// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';

/// The Go CLI, built once per test process.
Future<String>? _cli;

Future<String> _buildCli() async {
  final dir = Directory.systemTemp.createTempSync('plux_cli');
  final binary = '${dir.path}/plux';
  final built = await Process.run('go', [
    'build',
    '-o',
    binary,
    './cmd/plux',
  ], workingDirectory: '../../backend');
  if (built.exitCode != 0) fail('go build failed: ${built.stderr}');
  return binary;
}

/// Reads the JSON document at [path], lets [edit] change it and writes it
/// back.
void editJson(String path, void Function(Map<String, Object?> doc) edit) {
  final file = File(path);
  final doc = jsonDecode(file.readAsStringSync()) as Map<String, Object?>;
  edit(doc);
  file.writeAsStringSync(jsonEncode(doc));
}

/// Adds [page], a page document, to plugin [plugin] of the project in
/// [dir]: its file and its entry in the plugin's pages.
void addPage(String dir, String plugin, Map<String, Object?> page) {
  File('$dir/plugins/$plugin/pages/${page['key']}.page.json')
      .writeAsStringSync(jsonEncode(page));
  editJson('$dir/plugins/$plugin/plugin.json', (d) {
    d['pages'] = [...d['pages']! as List<Object?>, page['id']];
  });
}

/// Adds [component], a component document, to plugin [plugin] of the
/// project in [dir]; a plugin's components are the files of its
/// `components` directory.
void addComponent(String dir, String plugin, Map<String, Object?> component) {
  final components = Directory('$dir/plugins/$plugin/components')..createSync();
  File('${components.path}/${component['key']}.component.json')
      .writeAsStringSync(jsonEncode(component));
}

/// Compiles a copy of the document project [project], a directory of
/// `schema/testdata/documents`, with the Go CLI after [edit] changed the
/// copy in the directory it is given, as a test needs a page the golden
/// bundles do not have. Returns the bundles by key: `''` for the app's,
/// the plugin's key for each plugin's. Call it inside `runAsync`.
Future<Map<String, Uint8List>> compileDocuments(
  String project,
  void Function(String dir) edit,
) async {
  final work = Directory.systemTemp.createTempSync('plux_docs');
  addTearDown(() => work.deleteSync(recursive: true));
  final dir = '${work.path}/project';
  final copied = await Process.run('cp', [
    '-r',
    '../../schema/testdata/documents/$project',
    dir,
  ]);
  if (copied.exitCode != 0) fail('cp failed: ${copied.stderr}');
  edit(dir);
  final out = '${work.path}/out';
  final run = await Process.run(await (_cli ??= _buildCli()), [
    'build',
    '-o',
    out,
    dir,
  ]);
  if (run.exitCode != 0) fail('plux build failed: ${run.stdout}${run.stderr}');
  final bundles = <String, Uint8List>{};
  for (final f in Directory('$out/app').listSync().whereType<File>()) {
    if (f.path.endsWith('.pxb')) bundles[''] = f.readAsBytesSync();
  }
  for (final f in Directory('$out/plugins').listSync().whereType<File>()) {
    final name = f.uri.pathSegments.last;
    if (!name.endsWith('.pxb')) continue;
    bundles[name.substring(0, name.length - '.pxb'.length)] = f
        .readAsBytesSync();
  }
  return bundles;
}
