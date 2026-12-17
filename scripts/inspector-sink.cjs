#!/usr/bin/env node
'use strict';
const fs = require('fs');
const http = require('http');

const port = Number(process.argv[2]);
const file = process.argv[3];
http.createServer((req, res) => {
  let body = '';
  req.on('data', (chunk) => { body += chunk; });
  req.on('end', () => {
    res.setHeader('Access-Control-Allow-Origin', '*');
    res.setHeader('Access-Control-Allow-Headers', '*');
    res.setHeader('Access-Control-Allow-Methods', 'POST, OPTIONS');
    if (req.method === 'POST' && body) fs.appendFileSync(file, body.replace(/\r?\n/g, ' ') + '\n');
    res.statusCode = 204;
    res.end();
  });
}).listen(port, '127.0.0.1', () => { fs.writeFileSync(file, ''); });
