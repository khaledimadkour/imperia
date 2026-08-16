import sys

def main(args):

    if len(args) != 1:
        sys.stderr.write("Usage: python3 ./generate_ast.py <output_directory>")
        sys.exit(64)

    output_dir: str = args[0]

    define_ast(output_dir, "Expression", [
        "CommaExpr        : Vec<Expr>-expressions",
        "CastExpr         : Expr-expression, Token-as_operator, DataType-datatype",
        "TernaryExpr      : Expr-predicate, Token-conditional_operator, Expr-true_expr, Token-else_operator, Expr-false_expr",
        "LogicalExpr      : Expr-left, Token-operator, Expr-right",
        "BinaryExpr       : Expr-left, Token-operator, Expr-right",
        "UnaryExpr        : Token-operator, Expr-right",
        "CallExpr         : Expr-callee, Token-paren, Vec<Expr>-arguments",
        "GetExpr          : Expr-object, Token-name",
        "IndexExpr        : Expr-object, Token-bracket, Expr-index",
        "SliceExpr        : Expr-object, Token-bracket, Option<Expr>-start, Option<Expr>-end",
        "GroupingExpr     : Expr-expression",
        "LiteralExpr      : Option<Object>-value",
        "InterpolatedExpr : Vec<Expr>-parts",
        "ArrayExpr        : Vec<Expr>-elements",
        "TupleExpr        : Vec<Expr>-elements",
        "StructInitExpr   : Token-name, Vec<FieldInit>-fields",
        "LambdaExpr       : Vec<Param>-params, Option<DataType>-return_type, Box<Statement>-body",
        "VariableExpr     : Token-name",
    ], extra_structs=[
        "FieldInit : Token-name, Option<Expr>-value",
    ])

    define_ast(output_dir, "Statement", [
        "Block         : Vec<Statement>-statements, Option<Expression>-trailing_expr",
        "ExprStatement : Expression-expression",
        "Let           : Token-name, Option<DataType>-datatype, Option<Expression>-initializer",
        "Assign        : Expression-target, Token-operator, Expression-value",
        "Proclaim      : Expression-expression",
        "Raise         : Expression-expression",
        "If            : Expression-condition, Box<Statement>-then_branch, Option<Box<Statement>>-else_branch",
        "Case          : Expression-subject, Vec<CaseArm>-arms, Option<Box<Statement>>-otherwise_branch",
        "For           : Token-name, Expression-iterable, Option<Expression>-range_end, Box<Statement>-body",
        "While         : Expression-condition, Box<Statement>-body",
        "DoWhile       : Box<Statement>-body, Expression-condition",
        "Try           : Box<Statement>-block, Vec<CatchClause>-catches",
        "Return        : Token-keyword, Option<Expression>-value",
        "Break         : //-//",
        "Continue      : //-//",
        "Import        : Vec<Token>-path, Option<Token>-alias",
        "Alias         : Option<Token>-visibility, Token-name, Vec<GenericParam>-generics, DataType-datatype",
        "Function      : Option<Token>-visibility, Option<Token>-purity, Token-name, Vec<GenericParam>-generics, Vec<Param>-params, Option<DataType>-return_type, Box<Statement>-body",
        "FunctionSig   : Option<Token>-visibility, Option<Token>-purity, Token-name, Vec<GenericParam>-generics, Vec<Param>-params, Option<DataType>-return_type",
        "Class         : Option<Token>-visibility, Token-name, Vec<GenericParam>-generics, Vec<DataType>-supertypes, Vec<Field>-fields, Vec<Statement>-methods",
        "Trait         : Option<Token>-visibility, Token-name, Vec<GenericParam>-generics, Vec<DataType>-supertypes, Vec<Statement>-methods",
        "Struct        : Option<Token>-visibility, Token-name, Vec<GenericParam>-generics, Vec<Field>-fields",
        "Enum          : Option<Token>-visibility, Token-name, Vec<GenericParam>-generics, Vec<EnumVariant>-variants",
        "Const         : Option<Token>-visibility, Token-name, DataType-datatype, Expression-value",
    ], extra_structs=[
        "Param        : Token-name, DataType-datatype",
        "Field        : Option<Token>-visibility, Token-name, DataType-datatype",
        "GenericParam : Token-name, Vec<DataType>-bounds",
        "EnumVariant  : Token-name, Vec<DataType>-fields",
        "CaseArm      : Pattern-pattern, Box<Statement>-body",
        "CatchClause  : Token-name, DataType-datatype, Box<Statement>-body",
    ])

    define_ast(output_dir, "Pattern", [
        "WildcardPattern     : //-//",
        "LiteralPattern      : Expr-value",
        "CapturePattern      : Token-name",
        "StructPattern       : Token-name, Vec<FieldPattern>-fields",
        "TupleVariantPattern : Token-name, Vec<Pattern>-elements",
        "TuplePattern        : Vec<Pattern>-elements",
    ], extra_structs=[
        "FieldPattern : Token-name, Option<Pattern>-pattern",
    ])


def get_suffix(base_name: str) -> str:
    return "Expr" if base_name == "Expression" else base_name


def write_imports(file, base_name: str):
    file.write("use crate::token::Token;\n")

    if base_name == "Expression":
        file.write("use std::{hash::{Hasher, Hash}, rc::Rc};\n")
        file.write("use crate::token::Object;\n")
        file.write("use crate::datatype::DataType;\n\n")
    elif base_name == "Statement":
        file.write("use crate::expression::Expression;\n")
        file.write("use crate::pattern::Pattern;\n")
        file.write("use crate::datatype::DataType;\n\n")
    elif base_name == "Pattern":
        file.write("use crate::expression::Expression as Expr;\n\n")


def define_ast(output_dir: str, base_name: str, types: list[str], extra_structs: list[str] = None):
    path: str = output_dir + "/" + base_name.lower() + ".rs"

    file = open(path, "w")

    write_imports(file, base_name)

    suffix = get_suffix(base_name)

    file.write(f"#[derive(PartialEq, Clone, Debug)]\n")
    file.write(f"pub enum {base_name} {{\n")

    for type in types:
        type_name = type.split(":")[0].strip()
        variant_name = type_name.removesuffix(suffix)
        if type.__contains__("//"):
            file.write(f"    {variant_name},\n")
        else:
            file.write(f"    {variant_name}({type_name}),\n")

    file.write("}\n\n")

    file.write(f"impl {base_name} {{\n")
    file.write("    pub fn accept<T>(&self, visitor: &mut dyn Visitor<T>) -> T {\n")
    file.write("        match self {\n")
    for type in types:
        type_name = type.split(":")[0].strip().removesuffix(suffix)
        if type.__contains__("//"):
            file.write(f"            {base_name}::{type_name} => visitor.visit_{type_name.lower()}_{base_name.lower()}(),\n")
        else:
            file.write(f"            {base_name}::{type_name}(expr) => visitor.visit_{type_name.lower()}_{base_name.lower()}(expr),\n")
    file.write("        }\n")
    file.write("    }\n")
    file.write("}\n")

    define_visitor(file, base_name, types, suffix)

    for type in types:
        (class_name, fields) = list(map(lambda x: x.strip(), type.split(":")))
        define_type(file, class_name, fields)

    if extra_structs:
        for struct in extra_structs:
            (class_name, fields) = list(map(lambda x: x.strip(), struct.split(":")))
            define_type(file, class_name, fields)

    if base_name == "Expression":
        file.write("#[derive(Clone)]\n")
        file.write("pub struct ExpressionKey(pub Rc<Expression>);\n")
        file.write("\n")
        file.write("impl PartialEq for ExpressionKey {\n")
        file.write("    fn eq(&self, other: &Self) -> bool {\n")
        file.write("        Rc::ptr_eq(&self.0, &other.0)\n")
        file.write("    }\n")
        file.write("}\n")
        file.write("\n")
        file.write("impl Eq for ExpressionKey {}\n")
        file.write("\n")
        file.write("impl Hash for ExpressionKey {\n")
        file.write("    fn hash<H: Hasher>(&self, state: &mut H) {\n")
        file.write("        // hash the pointer address\n")
        file.write("        (&*self.0 as *const Expression).hash(state);\n")
        file.write("    }\n")
        file.write("}\n")
        file.write("\n")

    file.close()


def define_visitor(file, base_name: str, types: list[str], suffix: str):
    file.write("pub trait Visitor<T> {\n")

    for type in types:
        type_name = type.split(":")[0].strip()
        clean_type_name = type_name.lower().removesuffix(suffix.lower())
        if type.__contains__("//"):
            file.write(f"    fn visit_{clean_type_name}_{base_name.lower()}(&mut self) -> T;\n")
        else:
            file.write(f"    fn visit_{clean_type_name}_{base_name.lower()}(&mut self, {base_name.lower()}: &{type_name}) -> T;\n")

    file.write("}\n\n")


def define_type(file, class_name: str, fields: str):

    if fields.__contains__("//"):
        return

    file.write(f"#[derive(PartialEq, Clone, Debug)]\n")
    file.write(f"pub struct {class_name} {{\n")

    for field in fields.split(", "):
        (datatype, name) = field.split("-")
        file.write(f"    pub {name}: {datatype},\n")

    file.write("}\n\n")


if __name__ == "__main__":
    # Slices sys.argv to pass only the actual arguments to main()
    main(sys.argv[1:])