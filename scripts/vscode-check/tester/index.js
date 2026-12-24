'use strict';
// --extensionTestsPath の入口。UBNFC_CHECK_SCENARIO の台本を 1 本だけ動かす。
const lib = require('./lib');

exports.run = async () => {
  await lib.connect();
  const tracker = lib.watchDebug();
  try {
    await require(`./${lib.env.UBNFC_CHECK_SCENARIO}.js`)(lib);
  } catch (error) {
    lib.record('台本の実行', false, String(error && error.stack || error));
  } finally {
    tracker.dispose();
    lib.fs.writeFileSync(lib.path.join(lib.OUT, `${lib.TAG}-dap.json`), lib.wire.map(m => JSON.stringify(m)).join('\n') + '\n');
  }
};
