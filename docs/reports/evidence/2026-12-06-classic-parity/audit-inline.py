import json,pathlib,os,subprocess,tempfile,collections,concurrent.futures,hashlib
work=pathlib.Path(os.environ['BANTO_WORK']); binary=pathlib.Path(os.environ['CARGO_TARGET_DIR'])/'debug/ubnfc'; grams={}; dest=pathlib.Path('docs/reports/evidence/2026-12-06-classic-parity')

root=work/'external/unlaxer-parser'
def walk(value,pointer):
 if isinstance(value,dict):
  for key,child in value.items():walk(child,pointer+'/'+key)
 elif isinstance(value,list):
  for index,child in enumerate(value):walk(child,pointer+'/'+str(index))
 elif isinstance(value,str) and 'grammar ' in value and '{' in value and ('::=' in value or 'token ' in value):
  grams.setdefault(hashlib.sha256(value.encode()).hexdigest(),(pointer,value))
for directory in ['spec-corpus','conformance','unlaxer-dsl/src/test/resources']:
 for path in sorted((root/directory).rglob('*.json')):
  try:walk(json.loads(path.read_text()),str(path.relative_to(root)))
  except (ValueError,UnicodeError):pass

def check(item):
 sha,(pointer,source)=item; row={'source':pointer,'sha256':sha}
 with tempfile.TemporaryDirectory(dir=work) as d:
  p=pathlib.Path(d)/'grammar.ubnf'; p.write_text(source)
  try:
   out=subprocess.run([str(binary),'validate','--grammar',str(p),'--format','json'],capture_output=True,text=True,timeout=8)
   row['validate_exit']=out.returncode
   try:row['diagnostics']=json.loads(out.stdout)
   except ValueError:row['error']=(out.stdout+out.stderr)[:1200]
   if out.returncode==0:
    out=subprocess.run([str(binary),'ir','--grammar',str(p),'--out','/dev/null'],capture_output=True,text=True,timeout=8)
    row['ir_exit']=out.returncode
    if out.returncode:row['ir_error']=out.stderr[:1200]
  except subprocess.TimeoutExpired:row['timeout']=True
  return json.loads(json.dumps(row,ensure_ascii=False).replace(str(p),'INLINE.ubnf').replace(str(work),'WORK'))
with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool: rows=list(pool.map(check,sorted(grams.items(),key=lambda x:x[1][0])))
(dest/'pin-inline-front.json').write_text('[\n'+',\n'.join(json.dumps(x,ensure_ascii=False,separators=(',',':')) for x in rows)+'\n]\n')
print(len(rows),collections.Counter((r.get('validate_exit'),r.get('ir_exit'),r.get('timeout')) for r in rows))
print(collections.Counter(i['code'] for r in rows for i in r.get('diagnostics',{}).get('issues',[])))
