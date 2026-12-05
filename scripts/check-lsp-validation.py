#!/usr/bin/env python3
"""Java/Rust 共通の front CLI・ファイル更新を含む stdio fixture。標準ライブラリのみ。"""
import argparse, json, pathlib, queue, subprocess, sys, tempfile, threading
p=argparse.ArgumentParser();p.add_argument('--fixture',required=True);p.add_argument('--front');p.add_argument('--backend',choices=['java','rust'],required=True);p.add_argument('--record',action='store_true');p.add_argument('server',nargs=argparse.REMAINDER);a=p.parse_args()
fixture=pathlib.Path(a.fixture);data=json.loads(fixture.read_text());server=a.server[1:] if a.server[:1]==['--'] else a.server

def replace(value,root):
    if isinstance(value,str):return value.replace('$ROOT_URI',root.as_uri()).replace('$ROOT',str(root))
    if isinstance(value,list):return [replace(v,root) for v in value]
    if isinstance(value,dict):return {k:replace(v,root) for k,v in value.items()}
    return value

def external_rows(responses):
    return [d for response in responses for d in response.get('params',{}).get('diagnostics',[]) if d.get('source') in ['ubnfc-front','ubnfc-catalog']]

def frames(stream,messages):
    try:
        while True:
            header=stream.readline()
            if not header:return
            assert header.lower().startswith(b'content-length:'),header
            size=int(header.split(b':',1)[1])
            while stream.readline() not in [b'\r\n',b'\n']:pass
            body=stream.read(size);assert len(body)==size
            messages.put(json.loads(body))
    except BaseException as error:messages.put(error)

for session in data['sessions']:
    with tempfile.TemporaryDirectory(prefix='lsp-front-') as directory:
        root=pathlib.Path(directory)
        def write(files):
            for name,content in files.items():
                path=root/name;path.parent.mkdir(parents=True,exist_ok=True)
                if content is None:path.unlink(missing_ok=True)
                elif isinstance(content,dict):
                    if content.get('directory'):path.mkdir(exist_ok=True)
                    elif 'bytes' in content:path.write_bytes(bytes(content['bytes']))
                    else:path.write_text(content['repeat']*content['count'])
                else:path.write_text(replace(content,root))
        write(session.get('files',{}))
        mode=session['validator'];command=server[:]
        if mode!='none':
            if mode=='front': validator=a.front
            elif mode=='relative':validator='relative-front'
            elif mode=='missing':validator=str(root/'missing')
            else:
                path=root/'front-script'
                scripts={'bad-json':"print('not JSON')",'failed':'raise SystemExit(2)','oversized':"print('x'*1048577)",'timeout':'import time; time.sleep(12)','report':"print("+repr(json.dumps({'issues':[{'code':'W-FIRST','message':'😀\r\n一番目','hint':'補足','severity':'WARNING'},{'code':'E-SECOND','message':'二番目','hint':'','severity':'ERROR'}]},ensure_ascii=False))+')','bad-shape':"print('{\"issues\":[{}]}')"}
                path.write_text('#!'+sys.executable+'\n'+scripts[mode]+'\n');path.chmod(0o700);validator=str(path)
            command+=['--validator',validator]
        process=subprocess.Popen(command,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        if session.get('reject'):
            output,error=process.communicate(timeout=20);assert process.returncode!=0 and not output,(mode,output,error);continue
        messages=queue.Queue();reader=threading.Thread(target=frames,args=(process.stdout,messages),daemon=True);reader.start()
        try:
            for row in session['exchanges']:
                write(row.get('files',{}))
                request=replace(row['request'],root);body=json.dumps(request,ensure_ascii=False).encode()
                process.stdin.write(f'Content-Length: {len(body)}\r\n\r\n'.encode()+body);process.stdin.flush()
                actual=[]
                for _ in range(row.get('responses',1)):
                    value=messages.get(timeout=30)
                    if isinstance(value,BaseException):raise value
                    if request['method']=='initialize':
                        caps=value['result']['capabilities'];value['result']={'capabilities':{'textDocumentSync':caps['textDocumentSync']}}
                    actual.append(value)
                if 'codes' in row:
                    codes=[d['code'] for response in actual for d in response.get('params',{}).get('diagnostics',[]) if d.get('source')==data.get('diagnosticSource','ubnfc-front')]
                    assert codes==row['codes'],(mode,request,codes,row['codes'],actual)
                if a.record:
                    # 一時領域に依存する URI だけを戻し、診断の全フィールドを固定する。
                    encoded=json.dumps(actual,ensure_ascii=False).replace(root.as_uri(),'$ROOT_URI').replace(str(root),'$ROOT')
                    recorded=json.loads(encoded)
                    if a.backend=='java':assert external_rows(recorded)==external_rows(row['expected']), (recorded,row['expected'])
                    if a.backend=='java' and recorded!=row['expected']:
                        row['javaExpected']=recorded;row['difference']='D-014 / D-020 / D-027 / D-112: 生成パーサの主構文診断の既存差。外部診断は共通。'
                    elif a.backend=='rust':row['expected']=recorded
                else:
                    expected=row.get('javaExpected',row['expected']) if a.backend=='java' else row['expected']
                    assert external_rows(row.get('javaExpected',row['expected']))==external_rows(row['expected'])
                    assert actual==replace(expected,root),(mode,request,actual,replace(expected,root))
            process.stdin.close()
            # Java の LSP4J executor は shutdown 後も待機するため既存 stdio テストと同様に終了する。
            if a.backend=='java':process.terminate()
            else:assert process.wait(timeout=20)==0
            process.wait(timeout=20)
            reader.join(timeout=5);assert not reader.is_alive() and messages.empty()
            for name,content in session.get('unchanged',{}).items():assert (root/name).read_text()==content
        finally:
            if process.poll() is None:process.kill()
            process.wait(timeout=20)
if a.record:fixture.write_text(json.dumps(data,ensure_ascii=False,indent=2)+'\n')
