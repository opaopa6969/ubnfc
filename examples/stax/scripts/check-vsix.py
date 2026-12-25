#!/usr/bin/env python3
"""VSIX 内の設定・同梱 client・生成サーバ・生成対応表を照合する（npm を使わない VSIX、#271）。"""
import io
import json
import sys
import xml.etree.ElementTree as ET
import zipfile

with zipfile.ZipFile(sys.argv[1]) as archive:
    names = archive.namelist()
    package = json.loads(archive.read('extension/package.json'))
    assert package['name'] == 'ubnfc-stax' and package['publisher'] == 'ubnfc', package
    assert package['main'] == './client/extension.js'
    assert package['activationEvents'] == ['onLanguage:stax']
    assert package['contributes']['languages'][0]['extensions'] == ['.stax']
    assert 'dependencies' not in package and 'devDependencies' not in package
    properties = package['contributes']['configuration']['properties']
    assert properties['ubnfcStax.server.backend']['enum'] == ['java', 'rust']
    # Java のサーバーへの引数と差し込み部品の classpath（#277）。stax は DAP を持たないので dapArgs は無い。
    assert properties['ubnfcStax.server.lspArgs']['default'] == [], properties
    assert properties['ubnfcStax.server.classpath']['scope'] == 'machine', properties
    assert 'ubnfcStax.server.dapArgs' not in properties, properties
    # 説明とコマンドの題は VS Code の表示言語で選ぶ（#297）。既定は日本語、英語は package.nls.en.json。
    nls = json.loads(archive.read('extension/package.nls.json'))
    nls_en = json.loads(archive.read('extension/package.nls.en.json'))
    assert nls.keys() == nls_en.keys(), (nls.keys(), nls_en.keys())
    assert package['contributes']['commands'][0]['title'] == '%command.restartServer%', package['contributes']['commands']
    assert nls['command.restartServer'] == 'stax (ubnfc): サーバーを再起動', nls
    assert nls_en['command.restartServer'] == 'stax (ubnfc): Restart the server', nls_en
    client = json.loads(archive.read('extension/client/ubnfc-client.json'))
    assert client == {'languageId': 'stax', 'name': 'stax (ubnfc)', 'section': 'ubnfcStax',
                      'serverJar': 'server/ubnfc-stax-lsp-server.jar', 'dapMainClass': None,
                      'lspMainClass': 'org.example.stax.lsp.ServerMain', 'javaVersion': 21}, client
    script = archive.read('extension/client/extension.js').decode()
    # 同梱の client は VS Code と Node.js の標準の module だけを読む。
    import re
    required = set(re.findall(r"require\('([^']+)'\)", script))
    assert required <= {'vscode', 'child_process', 'fs', 'os', 'path'}, required
    assert json.loads(archive.read('extension/syntaxes/stax.tmLanguage.json'))['scopeName'] == 'source.stax'
    grammar = package['contributes']['grammars'][0]
    assert grammar['scopeName'] == 'source.stax' and grammar['path'] == './syntaxes/stax.tmLanguage.json'
    manifest = json.loads(archive.read('extension/server/generation.json'))
    assert 'org/example/stax/lsp/ServerMain.java' in manifest['files']
    with zipfile.ZipFile(io.BytesIO(archive.read('extension/server/ubnfc-stax-lsp-server.jar'))) as jar:
        assert 'org/example/stax/lsp/ServerMain.class' in jar.namelist()
        assert 'org/example/stax/StaxParser.class' in jar.namelist()
    vsix = ET.fromstring(archive.read('extension.vsixmanifest'))
    ns = {'v': 'http://schemas.microsoft.com/developer/vsx-schema/2011'}
    identity = vsix.find('v:Metadata/v:Identity', ns)
    assert (identity.get('Id'), identity.get('Publisher'), identity.get('Version')) == ('ubnfc-stax', 'ubnfc', '0.1.0')
    types = ET.fromstring(archive.read('[Content_Types].xml'))
    covered = {e.get('Extension') for e in types} | {e.get('PartName') for e in types}
    for name in names:
        file = name.rsplit('/', 1)[-1]
        assert ('.' + file.rsplit('.', 1)[1].lower() if '.' in file[1:] else '/' + name) in covered or name == '[Content_Types].xml', name
    assert not any(p.startswith(('extension/node_modules/', 'extension/src/', 'extension/out/')) for p in names), names
print('VSIX の設定・同梱 client・生成サーバ・生成対応表を確認')
