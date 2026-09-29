function load(name) {
  const plugin = require('./plugins/' + name);
  return plugin();
}

module.exports = { load };
