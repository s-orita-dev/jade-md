Connect through the bastion host. #dev/snippets

```bash
ssh -J {{user}}@bastion.example.com {{user}}@{{host}} -p {{port:22,2222}}
```
