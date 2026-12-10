// All compiler I/O is limited to regular checkout files and the pinned default libraries.
const fs = require('node:fs');
const { implementationFinder } = require('./implementation.cjs');
const path = require('node:path');

function projects(ts, lib, root, files) {
  const directories = new Map();
  const regular = new Set();
  function inventory(dir) {
    const entries = { files: [], directories: [] };
    directories.set(dir, entries);
    for (const item of fs.readdirSync(dir, { withFileTypes: true })) {
      if (item.name === 'node_modules') throw Error('node_modules present in checkout');
      if (item.name === '.git') continue;
      const child = path.join(dir, item.name);
      if (item.isDirectory()) {
        entries.directories.push(item.name);
        inventory(child);
      } else if (item.isFile()) {
        entries.files.push(item.name);
        regular.add(child);
      }
    }
  }
  inventory(root);
  for (const name of fs.readdirSync(lib)) {
    if (/^lib(?:\..+)?\.d\.ts$/.test(name)) regular.add(path.join(lib, name));
  }
  const resolve = name => path.resolve(root, name);
  const io = {
    fileExists: name => regular.has(resolve(name)),
    directoryExists: name => directories.has(resolve(name)) || resolve(name) === lib,
    getDirectories: name => directories.get(resolve(name))?.directories ?? [],
    getCurrentDirectory: () => root,
    realpath: resolve,
    readFile: name => regular.has(resolve(name)) ? ts.sys.readFile(resolve(name)) : undefined,
    readDirectory: (dir, ext, exclude, include, depth) => ts.matchFiles(
      resolve(dir), ext, exclude, include, true, root, depth,
      name => directories.get(resolve(name)) ?? { files: [], directories: [] }, resolve),
  };
  const groups = new Map();
  const configFor = new Map();
  for (const file of files) {
    const config = ts.findConfigFile(path.dirname(resolve(file)), io.fileExists) ?? '';
    configFor.set(file, config);
    if (!groups.has(config)) groups.set(config, []);
    groups.get(config).push(resolve(file));
  }
  const cache = new Map();
  return file => {
    const config = configFor.get(file);
    if (!cache.has(config)) {
      let options = { allowJs: true, jsx: ts.JsxEmit.Preserve };
      let names = [];
      if (config) {
        const read = ts.readConfigFile(config, io.readFile);
        if (read.error) throw Error('invalid tsconfig: ' + config);
        const parsed = ts.parseJsonConfigFileContent(read.config, { ...io, useCaseSensitiveFileNames: true },
          path.dirname(config), {}, config);
        options = parsed.options;
        names = parsed.fileNames;
      }
      // Never use language-service plugins, emit, custom transformers or project builders.
      options = { ...options, noEmit: true, plugins: [], traceResolution: false };
      const host = Object.assign(ts.createCompilerHost(options, true), io, {
        writeFile() { throw Error('compiler write refused'); },
      });
      const program = ts.createProgram([...new Set([...names, ...groups.get(config)])], options, host);
      const checker = program.getTypeChecker();
      cache.set(config, { program, checker, implementation: implementationFinder(ts, program, checker) });
    }
    return cache.get(config);
  };
}
module.exports = { projects };
