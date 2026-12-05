import pathlib, subprocess, json, os, hashlib, collections
work=pathlib.Path(os.environ['BANTO_WORK']); binary=pathlib.Path(os.environ['CARGO_TARGET_DIR'])/'debug/ubnfc'
out=pathlib.Path('docs/reports/evidence/2026-12-06-classic-parity')
for label, dirname in [('pin','unlaxer-parser'),('master','classic-master')]:
 root=work/'external'/dirname; rows=[]
 for path in sorted(root.rglob('*.ubnf')):
  if '.git' in path.parts: continue
  row={'path':str(path.relative_to(root)),'sha256':hashlib.sha256(path.read_bytes()).hexdigest()}
  try:
   r=subprocess.run([str(binary),'validate','--grammar',str(path),'--format','json'],capture_output=True,text=True,timeout=15)
   row['validate_exit']=r.returncode
   try: row['diagnostics']=json.loads(r.stdout)
   except ValueError: row['error']=(r.stdout+r.stderr).replace(str(root),'CLASSIC')[:2000]
   r=subprocess.run([str(binary),'ir','--grammar',str(path),'--out','/dev/null'],capture_output=True,text=True,timeout=15)
   row['ir_exit']=r.returncode
   if r.returncode: row['ir_error']=r.stderr.replace(str(root),'CLASSIC')[:2000]
  except subprocess.TimeoutExpired: row['timeout']=True
  # 絶対パスを証跡に残さない。
  rows.append(json.loads(json.dumps(row,ensure_ascii=False).replace(str(root),'CLASSIC')))
 (out/(label+'-front.json')).write_text('[\n'+',\n'.join(json.dumps(x,ensure_ascii=False,separators=(',',':')) for x in rows)+'\n]\n')
 print(label,len(rows),dict(collections.Counter((x.get('validate_exit'),x.get('ir_exit')) for x in rows)),flush=True)
